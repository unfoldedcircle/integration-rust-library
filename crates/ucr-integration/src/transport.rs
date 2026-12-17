//! The WebSocket server: accepts Remotes and runs one task per connection. With the feature
//! `artwork` it also answers requests for artwork.

#[cfg(feature = "artwork")]
mod http;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use futures_util::future::join_all;
use futures_util::{SinkExt, StreamExt};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc::error::TrySendError;
use tokio::sync::{OwnedSemaphorePermit, Semaphore, mpsc};
use tokio::task::JoinSet;
use tokio::time::{Instant, MissedTickBehavior, timeout, timeout_at};
use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tokio_tungstenite::tungstenite::http::StatusCode;
use tokio_tungstenite::tungstenite::protocol::{CloseFrame, WebSocketConfig};
use tokio_tungstenite::tungstenite::{Bytes, Message};
use tokio_tungstenite::{WebSocketStream, accept_hdr_async_with_config};
use tokio_util::sync::CancellationToken;
use tracing::{Instrument, Level, debug, info, info_span, warn};

use crate::MessageTracing;
use crate::auth::token_matches;
use crate::engine::core::{ConnId, Input};
use crate::engine::{Batch, Command, Link, OUTBOUND_QUEUE, Outbound};
use crate::protocol::voice::{self, NotProtobuf, VoiceFrame};
use crate::protocol::{self, trace};

#[cfg(feature = "artwork")]
pub(crate) use self::http::Serving;

/// The header of the connection request that may carry the token.
const AUTH_HEADER: &str = "auth-token";
/// WebSocket close code "going away".
const CLOSE_AWAY: u16 = 1001;
/// How long a Remote has to complete the TLS handshake, and then the WebSocket handshake.
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
/// How long writing one message may take.
const WRITE_TIMEOUT: Duration = Duration::from_secs(10);
/// How long a Remote has to answer a close frame before the connection is dropped.
const CLOSE_TIMEOUT: Duration = Duration::from_secs(2);
/// How long open connections have to close when the driver shuts down.
const SHUTDOWN_GRACE: Duration = Duration::from_secs(5);
/// The pause after the listener failed to accept, so that a lasting failure is not a busy loop.
const ACCEPT_RETRY: Duration = Duration::from_millis(100);

/// The settings of the server.
pub(crate) struct Config {
    pub(crate) token: Option<String>,
    pub(crate) ping_interval: Duration,
    pub(crate) idle_timeout: Duration,
    pub(crate) max_message_size: usize,
    /// How many connections may be open at once, in their handshake or not.
    pub(crate) max_connections: usize,
    pub(crate) tracing: MessageTracing,
    /// The artwork the listeners serve.
    #[cfg(feature = "artwork")]
    pub(crate) artwork: Arc<Serving>,
}

/// A socket Remotes connect to.
pub(crate) struct Listener {
    pub(crate) socket: TcpListener,
    pub(crate) security: Security,
}

/// What the connections of a listener speak below WebSocket.
#[derive(Clone)]
pub(crate) enum Security {
    /// Nothing: plain WebSocket.
    Plain,
    /// TLS: secure WebSocket.
    #[cfg(feature = "tls")]
    Tls(tokio_rustls::TlsAcceptor),
}

/// Accepts connections on all listeners until `shutdown` is cancelled, then closes them.
pub(crate) async fn serve(
    listeners: Vec<Listener>,
    config: Arc<Config>,
    commands: mpsc::Sender<Command>,
    shutdown: CancellationToken,
) {
    // The listeners number and count their connections together.
    let last_conn = Arc::new(AtomicU64::new(0));
    let open = Arc::new(Open {
        slots: Arc::new(Semaphore::new(config.max_connections)),
        refusing: AtomicBool::new(false),
    });
    let accepting = listeners.into_iter().map(|listener| {
        accept(
            listener,
            last_conn.clone(),
            open.clone(),
            config.clone(),
            commands.clone(),
            shutdown.clone(),
        )
    });
    join_all(accepting).await;
}

/// The connections that are open, of all listeners.
struct Open {
    /// One for each connection that may still open.
    slots: Arc<Semaphore>,
    /// Whether connections are refused since the last one was taken, so that a flood of them
    /// logs one warning.
    refusing: AtomicBool,
}

/// Accepts the connections of one listener until `shutdown` is cancelled, then closes them.
async fn accept(
    listener: Listener,
    last_conn: Arc<AtomicU64>,
    open: Arc<Open>,
    config: Arc<Config>,
    commands: mpsc::Sender<Command>,
    shutdown: CancellationToken,
) {
    let mut connections = JoinSet::new();
    loop {
        tokio::select! {
            () = shutdown.cancelled() => break,
            // Forget connection tasks that have ended.
            Some(_) = connections.join_next() => {}
            accepted = listener.socket.accept() => match accepted {
                Ok((stream, peer)) => {
                    // Many more connections than Remotes mean that something is wrong: more
                    // of them would only take from the ones that work.
                    let Ok(slot) = open.slots.clone().try_acquire_owned() else {
                        if !open.refusing.swap(true, Ordering::Relaxed) {
                            warn!(%peer, max = config.max_connections, "refusing connections: too many are open");
                        }
                        drop(stream);
                        continue;
                    };
                    if open.refusing.swap(false, Ordering::Relaxed) {
                        info!("accepting connections again");
                    }
                    let conn: ConnId = last_conn.fetch_add(1, Ordering::Relaxed) + 1;
                    let span = info_span!("conn", id = conn, %peer);
                    #[cfg(feature = "artwork")]
                    let local = match stream.local_addr() {
                        Ok(local) => local,
                        Err(error) => {
                            debug!(%error, "connection dropped: its address is not known");
                            continue;
                        }
                    };
                    let accepted = Accepted {
                        conn,
                        slot,
                        #[cfg(feature = "artwork")]
                        local,
                        #[cfg(feature = "artwork")]
                        secure: !matches!(listener.security, Security::Plain),
                    };
                    let task = secure(
                        accepted,
                        stream,
                        listener.security.clone(),
                        config.clone(),
                        commands.clone(),
                        shutdown.clone(),
                    );
                    connections.spawn(task.instrument(span));
                }
                Err(error) => {
                    warn!(%error, "cannot accept a connection");
                    tokio::time::sleep(ACCEPT_RETRY).await;
                }
            },
        }
    }
    drop(listener);

    let closed = async { while connections.join_next().await.is_some() {} };
    if timeout(SHUTDOWN_GRACE, closed).await.is_err() {
        warn!("connections did not close in time");
        connections.shutdown().await;
    }
}

/// A connection that was accepted.
struct Accepted {
    conn: ConnId,
    /// Its place among the open connections, given back when it ends.
    slot: OwnedSemaphorePermit,
    /// The address it was accepted on, and whether it is TLS: the artwork URLs of the Remote
    /// name them.
    #[cfg(feature = "artwork")]
    local: std::net::SocketAddr,
    #[cfg(feature = "artwork")]
    secure: bool,
}

/// Does the TLS handshake of a connection that needs one, then serves the Remote.
async fn secure(
    accepted: Accepted,
    stream: TcpStream,
    security: Security,
    config: Arc<Config>,
    commands: mpsc::Sender<Command>,
    shutdown: CancellationToken,
) {
    match security {
        Security::Plain => connection(accepted, stream, config, commands, shutdown).await,
        #[cfg(feature = "tls")]
        Security::Tls(acceptor) => {
            match timeout(HANDSHAKE_TIMEOUT, acceptor.accept(stream)).await {
                Ok(Ok(stream)) => connection(accepted, stream, config, commands, shutdown).await,
                Ok(Err(error)) => info!(%error, "connection rejected: TLS handshake failed"),
                Err(_) => info!("connection rejected: TLS handshake not completed in time"),
            }
        }
    }
}

/// Serves one Remote until its connection ends. With the feature `artwork`, a request for
/// artwork is answered instead.
async fn connection<S>(
    accepted: Accepted,
    stream: S,
    config: Arc<Config>,
    commands: mpsc::Sender<Command>,
    shutdown: CancellationToken,
) where
    S: AsyncRead + AsyncWrite + Unpin + Send,
{
    let conn = accepted.conn;
    let deadline = Instant::now() + HANDSHAKE_TIMEOUT;
    #[cfg(feature = "artwork")]
    let (stream, artwork_base) = {
        let mut stream = stream;
        let head = match timeout_at(deadline, http::read_head(&mut stream)).await {
            Ok(Ok(head)) => head,
            Ok(Err(error)) => {
                info!(%error, "connection rejected");
                return;
            }
            Err(_) => {
                info!("connection rejected: handshake not completed in time");
                return;
            }
        };
        let stream = http::Replay::new(head.bytes, stream);
        let serving = config.artwork.clone();
        if head.http {
            tokio::select! {
                () = shutdown.cancelled() => {}
                () = http::serve(stream, accepted.slot, serving.clone()) => {}
            }
            return;
        }
        let base = serving.base(accepted.secure, head.host.as_deref(), accepted.local);
        (stream, base)
    };
    let _slot = accepted.slot;
    let Some((mut ws, header_auth)) = handshake(stream, &config, deadline).await else {
        return;
    };

    let (outbound, mut outbound_rx) = mpsc::channel(OUTBOUND_QUEUE);
    let cancel = CancellationToken::new();
    let link = Link {
        outbound,
        cancel: cancel.clone(),
        #[cfg(feature = "artwork")]
        artwork_base,
    };
    let open = Command::Open {
        conn,
        header_auth,
        link,
    };
    if commands.send(open).await.is_err() {
        return;
    }
    let _disconnect = Disconnect {
        conn,
        commands: commands.clone(),
    };
    info!("Remote connected");

    let mut heartbeat =
        tokio::time::interval_at(Instant::now() + config.ping_interval, config.ping_interval);
    heartbeat.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut last_received = Instant::now();

    // The code to close the connection with, or `None` if it is gone or does not respond.
    let close_code = loop {
        tokio::select! {
            () = shutdown.cancelled() => break Some(CLOSE_AWAY),
            () = cancel.cancelled() => break None,
            batch = outbound_rx.recv() => match batch {
                Some(batch) => {
                    if let Some(end) = write_batch(&mut ws, batch, &config).await {
                        break end;
                    }
                }
                // The engine has stopped.
                None => break Some(CLOSE_AWAY),
            },
            received = ws.next() => match received {
                Some(Ok(message)) => {
                    last_received = Instant::now();
                    match message {
                        Message::Text(text) => {
                            if config.tracing.incoming() {
                                trace_message("in", &text);
                            }
                            let input = match protocol::parse(&text) {
                                Ok(message) => Input::Message { conn, message },
                                Err(error) => Input::Invalid { conn, error },
                            };
                            if commands.send(Command::Input(input)).await.is_err() {
                                break Some(CLOSE_AWAY);
                            }
                        }
                        Message::Binary(data) => {
                            let bytes = data.len();
                            let input = match voice::decode(data) {
                                Ok(Some(frame)) => {
                                    if config.tracing.incoming() {
                                        trace_voice_frame(&frame, bytes);
                                    }
                                    Input::VoiceFrame { conn, frame }
                                }
                                Ok(None) => {
                                    debug!(bytes, "ignored a binary message of a newer Remote");
                                    continue;
                                }
                                Err(NotProtobuf) => Input::InvalidBinary { conn },
                            };
                            if commands.send(Command::Input(input)).await.is_err() {
                                break Some(CLOSE_AWAY);
                            }
                        }
                        // Pings are answered and a close is completed by the WebSocket layer;
                        // after a close the stream ends.
                        _ => {}
                    }
                }
                Some(Err(error)) => {
                    debug!(%error, "connection failed");
                    break None;
                }
                None => break None,
            },
            // When the idle time is over, not at the next ping after it.
            () = tokio::time::sleep_until(last_received + config.idle_timeout) => {
                info!("closing: nothing received from the Remote");
                break Some(CLOSE_AWAY);
            }
            _ = heartbeat.tick() => {
                if !write(&mut ws, Message::Ping(Bytes::new())).await {
                    break None;
                }
            }
        }
    };

    if let Some(code) = close_code {
        let frame = CloseFrame {
            code: code.into(),
            reason: "".into(),
        };
        // Dropping the connection right after the close frame could discard the frame on the
        // way, so wait for the Remote to answer it. Errors mean the connection is gone already.
        let closing = async {
            if ws.close(Some(frame)).await.is_ok() {
                while let Some(Ok(_)) = ws.next().await {}
            }
        };
        let _ = timeout(CLOSE_TIMEOUT, closing).await;
    }
    info!("Remote disconnected");
}

/// Tells the engine that a connection is gone when the connection task ends, also when it
/// panics: the engine would otherwise keep the session.
struct Disconnect {
    conn: ConnId,
    commands: mpsc::Sender<Command>,
}

impl Drop for Disconnect {
    fn drop(&mut self) {
        let gone = Command::Input(Input::Disconnected { conn: self.conn });
        match self.commands.try_send(gone) {
            // Sent, or the engine has stopped.
            Ok(()) | Err(TrySendError::Closed(_)) => {}
            // The engine is busy: tell it as soon as it has room.
            Err(TrySendError::Full(gone)) => {
                if let Ok(runtime) = tokio::runtime::Handle::try_current() {
                    let commands = self.commands.clone();
                    runtime.spawn(async move {
                        let _ = commands.send(gone).await;
                    });
                }
            }
        }
    }
}

/// Upgrades the connection to WebSocket, until `deadline`. With a token configured, a token in
/// the request must match; the returned flag tells whether one did.
async fn handshake<S>(
    stream: S,
    config: &Config,
    deadline: Instant,
) -> Option<(WebSocketStream<S>, bool)>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let mut header_auth = false;
    let check_token = |request: &Request, response: Response| {
        let given = request.headers().get(AUTH_HEADER);
        if let (Some(expected), Some(given)) = (&config.token, given) {
            let matches = given
                .to_str()
                .is_ok_and(|given| token_matches(expected, given));
            if !matches {
                let mut unauthorized = ErrorResponse::new(Some("invalid token".into()));
                *unauthorized.status_mut() = StatusCode::UNAUTHORIZED;
                return Err(unauthorized);
            }
            header_auth = true;
        }
        Ok(response)
    };
    let limits = WebSocketConfig::default()
        .max_message_size(Some(config.max_message_size))
        .max_frame_size(Some(config.max_message_size));

    let upgrade = accept_hdr_async_with_config(stream, check_token, Some(limits));
    match timeout_at(deadline, upgrade).await {
        Ok(Ok(ws)) => Some((ws, header_auth)),
        Ok(Err(error)) => {
            info!(%error, "connection rejected");
            None
        }
        Err(_) => {
            info!("connection rejected: handshake not completed in time");
            None
        }
    }
}

/// Writes the messages the engine sent in one step, in order. Returns how the connection ends,
/// if it does: with the close code of a close in the batch, or `None` if writing failed.
async fn write_batch<S>(
    ws: &mut WebSocketStream<S>,
    batch: Batch,
    config: &Config,
) -> Option<Option<u16>>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    for outbound in batch {
        match outbound {
            Outbound::Message(text) => {
                if config.tracing.outgoing() {
                    trace_message("out", &text);
                }
                if !write(ws, Message::text(text)).await {
                    return Some(None);
                }
            }
            Outbound::Close(code) => return Some(Some(code)),
        }
    }
    None
}

/// Writes a message. Returns whether the connection is still usable.
async fn write<S>(ws: &mut WebSocketStream<S>, message: Message) -> bool
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    match timeout(WRITE_TIMEOUT, ws.send(message)).await {
        Ok(Ok(())) => true,
        Ok(Err(error)) => {
            debug!(%error, "connection failed");
            false
        }
        Err(_) => {
            warn!("closing: the Remote does not read its messages");
            false
        }
    }
}

/// Logs a binary frame: what it is and how large, never the audio.
fn trace_voice_frame(frame: &VoiceFrame, bytes: usize) {
    match frame {
        VoiceFrame::Begin { session_id, .. } => {
            debug!(target: trace::TARGET, direction = "in", session_id, bytes, "voice_begin");
        }
        // Several per second.
        VoiceFrame::Data { session_id, .. } => {
            tracing::trace!(target: trace::TARGET, direction = "in", session_id, bytes, "voice_data");
        }
        VoiceFrame::End { session_id } => {
            debug!(target: trace::TARGET, direction = "in", session_id, bytes, "voice_end");
        }
    }
}

/// Logs a message without its secrets.
fn trace_message(direction: &'static str, text: &str) {
    if tracing::enabled!(target: trace::TARGET, Level::DEBUG) {
        debug!(target: trace::TARGET, direction, "{}", trace::redacted(text));
    }
}
