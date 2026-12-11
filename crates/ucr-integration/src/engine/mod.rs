//! The engine: the one task that owns the state of the driver.
//!
//! Connections and handles send it [`Command`]s through a bounded queue. It feeds them to the
//! [`Core`], which has no I/O, and applies the effects. It never waits for a Remote.

pub(crate) mod core;

use std::collections::HashMap;
use std::time::Duration;

use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use tracing::warn;

use self::core::{ConnId, Core, Effect, Input};
use crate::protocol::outgoing;

/// How many commands may wait for the engine. Senders wait when the queue is full.
pub(crate) const COMMAND_QUEUE: usize = 256;
/// How many messages may wait to be written to one Remote.
pub(crate) const OUTBOUND_QUEUE: usize = 256;
/// How long a Remote has to authenticate by message.
const AUTH_TIMEOUT: Duration = Duration::from_secs(10);

/// What the engine is asked to do.
pub(crate) enum Command {
    /// A Remote connected.
    Open {
        conn: ConnId,
        header_auth: bool,
        link: Link,
    },
    Input(Input),
}

/// What a connection task is asked to do.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Outbound {
    /// Send a text message.
    Message(String),
    /// Close the connection with a WebSocket close code.
    Close(u16),
}

/// The engine's side of a connection.
pub(crate) struct Link {
    pub(crate) outbound: mpsc::Sender<Outbound>,
    /// Ends the connection task at once.
    pub(crate) cancel: CancellationToken,
}

/// The connections the engine can send to.
#[derive(Default)]
struct Links(HashMap<ConnId, Link>);

impl Links {
    /// Queues something for a connection. A Remote that does not read what is sent to it is
    /// disconnected instead of waited for.
    fn send(&mut self, conn: ConnId, outbound: Outbound) {
        let Some(link) = self.0.get(&conn) else {
            return;
        };
        if link.outbound.try_send(outbound).is_err() {
            warn!(conn, "closing: the Remote does not read its messages");
            link.cancel.cancel();
            self.0.remove(&conn);
        }
    }
}

/// Runs the engine until `shutdown` is cancelled.
///
/// `sender` is the engine's own queue, for the timers it starts.
pub(crate) async fn run(
    mut core: Core,
    mut commands: mpsc::Receiver<Command>,
    sender: mpsc::WeakSender<Command>,
    shutdown: CancellationToken,
) {
    let mut links = Links::default();
    loop {
        let command = tokio::select! {
            () = shutdown.cancelled() => break,
            command = commands.recv() => match command {
                Some(command) => command,
                None => break,
            },
        };
        let input = match command {
            Command::Open {
                conn,
                header_auth,
                link,
            } => {
                links.0.insert(conn, link);
                Input::Connected { conn, header_auth }
            }
            Command::Input(input) => {
                if let Input::Disconnected { conn } = input {
                    links.0.remove(&conn);
                }
                input
            }
        };
        for effect in core.handle(input) {
            match effect {
                Effect::Send { conn, message } => {
                    links.send(conn, Outbound::Message(outgoing::to_text(&message)));
                }
                Effect::Close { conn, code } => links.send(conn, Outbound::Close(code)),
                Effect::StartAuthTimer { conn } => {
                    let sender = sender.clone();
                    tokio::spawn(async move {
                        tokio::time::sleep(AUTH_TIMEOUT).await;
                        if let Some(sender) = sender.upgrade() {
                            let timeout = Command::Input(Input::AuthTimeout { conn });
                            // An error means the engine has stopped.
                            let _ = sender.send(timeout).await;
                        }
                    });
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(capacity: usize) -> (Link, mpsc::Receiver<Outbound>, CancellationToken) {
        let (outbound, receiver) = mpsc::channel(capacity);
        let cancel = CancellationToken::new();
        let link = Link {
            outbound,
            cancel: cancel.clone(),
        };
        (link, receiver, cancel)
    }

    #[test]
    fn a_full_queue_closes_only_that_connection() {
        let (stalled, _stalled_rx, stalled_cancel) = link(1);
        let (healthy, mut healthy_rx, healthy_cancel) = link(2);
        let mut links = Links::default();
        links.0.insert(1, stalled);
        links.0.insert(2, healthy);

        for n in 0..2 {
            links.send(1, Outbound::Message(n.to_string()));
            links.send(2, Outbound::Message(n.to_string()));
        }

        assert!(stalled_cancel.is_cancelled());
        assert!(!links.0.contains_key(&1));
        assert!(!healthy_cancel.is_cancelled());
        assert_eq!(healthy_rx.try_recv(), Ok(Outbound::Message("0".into())));
        assert_eq!(healthy_rx.try_recv(), Ok(Outbound::Message("1".into())));

        // Nothing happens for a connection that is gone.
        links.send(1, Outbound::Close(1008));
    }

    #[test]
    fn a_connection_that_ended_is_dropped() {
        let (ended, ended_rx, ended_cancel) = link(1);
        drop(ended_rx);
        let mut links = Links::default();
        links.0.insert(1, ended);

        links.send(1, Outbound::Message("x".into()));
        assert!(ended_cancel.is_cancelled());
        assert!(links.0.is_empty());
    }
}
