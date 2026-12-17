//! Requests for artwork on the port of the WebSocket server.
//!
//! The head of every request is read first. A complete HTTP request that does not ask for a
//! WebSocket goes to `hyper`; everything else, malformed requests included, to the WebSocket
//! handshake with the same bytes.

use std::convert::Infallible;
use std::io;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Duration;

use bytes::Bytes;
use http_body_util::Full;
use hyper::header::{ALLOW, CACHE_CONTROL, CONTENT_LENGTH, CONTENT_TYPE, HeaderValue};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, ReadBuf};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tracing::debug;

use crate::artwork::{self, ArtworkStore, Served};

/// The longest request head that is looked at.
const MAX_HEAD: usize = 8 * 1024;
/// The most headers of a request that is looked at.
const MAX_HEADERS: usize = 64;
/// How many requests for artwork are served at a time. Twice as many as may load their image,
/// so that images in the cache are served while others load.
const MAX_SERVED: usize = 16;
/// How long serving a request may take.
const SERVE_TIMEOUT: Duration = Duration::from_secs(30);
/// How long a Remote may keep an image.
const CACHEABLE: &str = "public, max-age=86400";

/// What the listeners serve over HTTP.
pub(crate) struct Serving {
    store: ArtworkStore,
    /// The base of all artwork URLs, if one is set.
    base: Option<Arc<str>>,
    slots: Arc<Semaphore>,
}

impl Serving {
    pub(crate) fn new(store: ArtworkStore, base: Option<String>) -> Self {
        Self {
            store,
            base: base.map(Into::into),
            slots: Arc::new(Semaphore::new(MAX_SERVED)),
        }
    }

    /// Serves a store of no running driver, until `bind` replaces it.
    pub(crate) fn detached() -> Self {
        Self::new(ArtworkStore::detached(), None)
    }

    /// The base of the artwork URLs for a connection.
    pub(super) fn base(&self, secure: bool, host: Option<&str>, local: SocketAddr) -> Arc<str> {
        match &self.base {
            Some(base) => base.clone(),
            None => artwork::connection_base(secure, host, local).into(),
        }
    }
}

/// The start of a connection.
pub(super) struct Head {
    /// What was read.
    pub(super) bytes: Bytes,
    /// A complete HTTP request that does not ask for a WebSocket.
    pub(super) http: bool,
    /// The `Host` header of a complete request.
    pub(super) host: Option<String>,
}

/// Reads until the head of a request is complete, malformed or over 8 KiB, or the stream
/// ends.
pub(super) async fn read_head<S: AsyncRead + Unpin>(stream: &mut S) -> io::Result<Head> {
    let mut bytes = Vec::with_capacity(1024);
    loop {
        let mut chunk = [0; 1024];
        let room = chunk.len().min(MAX_HEAD - bytes.len());
        let read = stream.read(&mut chunk[..room]).await?;
        bytes.extend_from_slice(&chunk[..read]);
        let mut headers = [httparse::EMPTY_HEADER; MAX_HEADERS];
        let mut request = httparse::Request::new(&mut headers);
        let parsed = match request.parse(&bytes) {
            Ok(httparse::Status::Complete(_)) => Some((
                !wants_websocket(request.headers),
                header(request.headers, "host"),
            )),
            Ok(httparse::Status::Partial) if read > 0 && bytes.len() < MAX_HEAD => None,
            _ => Some((false, None)),
        };
        if let Some((http, host)) = parsed {
            return Ok(Head {
                bytes: bytes.into(),
                http,
                host,
            });
        }
    }
}

/// Whether the request asks for a WebSocket: `Upgrade: websocket`, in any letter case and also
/// in a list.
fn wants_websocket(headers: &[httparse::Header<'_>]) -> bool {
    headers
        .iter()
        .filter(|header| header.name.eq_ignore_ascii_case("upgrade"))
        .filter_map(|header| std::str::from_utf8(header.value).ok())
        .flat_map(|value| value.split(','))
        .any(|protocol| protocol.trim().eq_ignore_ascii_case("websocket"))
}

fn header(headers: &[httparse::Header<'_>], name: &str) -> Option<String> {
    let header = headers.iter().find(|h| h.name.eq_ignore_ascii_case(name))?;
    std::str::from_utf8(header.value).ok().map(str::to_owned)
}

/// A stream that returns the bytes that were read from it once more.
pub(super) struct Replay<S> {
    head: Bytes,
    stream: S,
}

impl<S> Replay<S> {
    pub(super) fn new(head: Bytes, stream: S) -> Self {
        Self { head, stream }
    }
}

impl<S: AsyncRead + Unpin> AsyncRead for Replay<S> {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        if this.head.is_empty() {
            return Pin::new(&mut this.stream).poll_read(cx, buf);
        }
        let len = this.head.len().min(buf.remaining());
        buf.put_slice(&this.head.split_to(len));
        Poll::Ready(Ok(()))
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for Replay<S> {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.get_mut().stream).poll_write(cx, buf)
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().stream).poll_flush(cx)
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().stream).poll_shutdown(cx)
    }

    fn poll_write_vectored(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bufs: &[io::IoSlice<'_>],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.get_mut().stream).poll_write_vectored(cx, bufs)
    }

    fn is_write_vectored(&self) -> bool {
        self.stream.is_write_vectored()
    }
}

/// Answers one HTTP request. With a slot for it, the place of the connection among those of
/// the Remotes is given back; without one, the request is answered with 503 and keeps it.
pub(super) async fn serve<S>(
    stream: S,
    connection_slot: OwnedSemaphorePermit,
    serving: Arc<Serving>,
) where
    S: AsyncRead + AsyncWrite + Unpin + Send,
{
    let slot = serving.slots.clone().try_acquire_owned().ok();
    let busy = slot.is_none();
    let _held = match slot {
        Some(slot) => {
            drop(connection_slot);
            slot
        }
        None => connection_slot,
    };
    let store = serving.store.clone();
    let service = service_fn(move |request| {
        let store = store.clone();
        async move {
            let response = if busy {
                status(StatusCode::SERVICE_UNAVAILABLE)
            } else {
                answer(&store, request).await
            };
            Ok::<_, Infallible>(response)
        }
    });
    let connection = http1::Builder::new()
        .keep_alive(false)
        .serve_connection(TokioIo::new(stream), service);
    match tokio::time::timeout(SERVE_TIMEOUT, connection).await {
        Ok(Ok(())) => {}
        Ok(Err(error)) => debug!(%error, "an artwork request failed"),
        Err(_) => debug!("an artwork request took too long"),
    }
}

/// The answer to a request: an image the store has, or why not.
async fn answer<B>(store: &ArtworkStore, request: Request<B>) -> Response<Full<Bytes>> {
    if !matches!(*request.method(), Method::GET | Method::HEAD) {
        let mut response = status(StatusCode::METHOD_NOT_ALLOWED);
        let allowed = HeaderValue::from_static("GET, HEAD");
        response.headers_mut().insert(ALLOW, allowed);
        return response;
    }
    let Some((name, size)) = artwork::parse_path(request.uri().path()) else {
        return status(StatusCode::NOT_FOUND);
    };
    match store.serve(name, size).await {
        Served::Image { image, cacheable } => {
            let length = image.bytes().len();
            let body = match *request.method() {
                Method::HEAD => Bytes::new(),
                _ => image.bytes().clone(),
            };
            let mut response = Response::new(Full::new(body));
            let headers = response.headers_mut();
            let mime = HeaderValue::from_static(image.format().mime());
            headers.insert(CONTENT_TYPE, mime);
            headers.insert(CONTENT_LENGTH, HeaderValue::from(length));
            let cache = if cacheable { CACHEABLE } else { "no-store" };
            headers.insert(CACHE_CONTROL, HeaderValue::from_static(cache));
            response
        }
        Served::NotFound => status(StatusCode::NOT_FOUND),
        Served::Busy => status(StatusCode::SERVICE_UNAVAILABLE),
        Served::Failed => {
            let mut response = status(StatusCode::BAD_GATEWAY);
            let no_store = HeaderValue::from_static("no-store");
            response.headers_mut().insert(CACHE_CONTROL, no_store);
            response
        }
    }
}

fn status(status: StatusCode) -> Response<Full<Bytes>> {
    let mut response = Response::new(Full::new(Bytes::new()));
    *response.status_mut() = status;
    response
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncWriteExt, duplex};

    use super::*;
    use crate::artwork::Form;

    /// Reads the head of `request`, written one byte at a time.
    async fn head(request: &[u8]) -> Head {
        let (mut client, mut server) = duplex(1);
        let request = request.to_vec();
        tokio::spawn(async move {
            let _ = client.write_all(&request).await;
            // Kept open: the reader decides when to stop.
            std::future::pending::<()>().await;
        });
        read_head(&mut server).await.unwrap()
    }

    #[tokio::test]
    async fn a_request_is_told_from_a_websocket_request() {
        let get = b"GET /artwork/ab/normal HTTP/1.1\r\nHost: nas.example:9999\r\n\r\n";
        let read = head(get).await;
        assert!(read.http);
        assert_eq!(read.host.as_deref(), Some("nas.example:9999"));
        assert_eq!(read.bytes.as_ref(), get);

        for upgrade in ["websocket", "WebSocket", "h2c, websocket", " WEBSOCKET "] {
            let request = format!(
                "GET /artwork/ab/normal HTTP/1.1\r\nHost: h\r\nconnection: upgrade\r\nupgrade:{upgrade}\r\n\r\n"
            );
            let read = head(request.as_bytes()).await;
            assert!(!read.http, "{upgrade}");
            assert_eq!(read.host.as_deref(), Some("h"));
        }
        // Another protocol is HTTP.
        let h2c = b"GET / HTTP/1.1\r\nUpgrade: h2c\r\n\r\n";
        assert!(head(h2c).await.http);
    }

    #[tokio::test]
    async fn what_is_not_a_complete_request_goes_to_the_handshake() {
        // Read up to the first byte that is wrong: the rest stays in the stream.
        let malformed = head(b"GARBAGE \x01\r\n\r\n").await;
        assert!(!malformed.http);
        assert_eq!(malformed.bytes.as_ref(), b"GARBAGE \x01");

        let long = format!("GET / HTTP/1.1\r\nX-Long: {}\r\n\r\n", "a".repeat(9000));
        let read = head(long.as_bytes()).await;
        assert!(!read.http);
        assert_eq!(read.bytes.len(), MAX_HEAD);

        // The stream ends before the head does.
        let (mut client, mut server) = duplex(64);
        client.write_all(b"GET / HTT").await.unwrap();
        drop(client);
        let read = read_head(&mut server).await.unwrap();
        assert!(!read.http);
        assert_eq!(read.bytes.as_ref(), b"GET / HTT");
    }

    #[tokio::test]
    async fn the_bytes_that_were_read_are_read_again() {
        let (mut client, server) = duplex(64);
        client.write_all(b" world").await.unwrap();
        drop(client);
        let mut replay = Replay::new(Bytes::from_static(b"hello"), server);
        let mut all = String::new();
        replay.read_to_string(&mut all).await.unwrap();
        assert_eq!(all, "hello world");
    }

    /// The answer to `request`, with a store that has an image and a source that fails.
    async fn ask(serving: Arc<Serving>, request: &str) -> String {
        let (mut client, server) = duplex(1024 * 1024);
        client.write_all(request.as_bytes()).await.unwrap();
        let slot = Arc::new(Semaphore::new(1)).acquire_owned().await.unwrap();
        let served = tokio::spawn(serve(server, slot, serving));
        let mut answer = Vec::new();
        client.read_to_end(&mut answer).await.unwrap();
        served.await.unwrap();
        String::from_utf8_lossy(&answer).into_owned()
    }

    fn name(artwork: &artwork::Artwork) -> String {
        match &artwork.0 {
            Form::Reference { name, .. } => name.to_string(),
            Form::Embedded(_) => panic!("not a reference"),
        }
    }

    #[tokio::test]
    async fn requests_are_answered() {
        let store = ArtworkStore::detached();
        let image = crate::artwork::image_for_tests();
        let artwork = store.load(image.clone()).await.unwrap();
        let broken = store.defer(b"broken".to_vec());
        let serving = Arc::new(Serving::new(store, None));
        let get = |path: String| format!("GET {path} HTTP/1.1\r\nHost: h\r\n\r\n");

        let ok = ask(
            serving.clone(),
            &get(format!("/artwork/{}/normal", name(&artwork))),
        )
        .await;
        assert!(ok.starts_with("HTTP/1.1 200 OK\r\n"), "{ok}");
        let ok = ok.to_ascii_lowercase();
        assert!(ok.contains("content-type: image/png\r\n"), "{ok}");
        assert!(
            ok.contains(&format!("content-length: {}\r\n", image.len())),
            "{ok}"
        );
        assert!(
            ok.contains("cache-control: public, max-age=86400\r\n"),
            "{ok}"
        );
        assert!(ok.ends_with(&String::from_utf8_lossy(&image).to_ascii_lowercase()));

        // HEAD: the headers only.
        let path = format!("/artwork/{}/normal", name(&artwork));
        let head = ask(
            serving.clone(),
            &format!("HEAD {path} HTTP/1.1\r\nHost: h\r\n\r\n"),
        )
        .await;
        assert!(head.starts_with("HTTP/1.1 200 OK\r\n"), "{head}");
        assert!(
            head.to_ascii_lowercase()
                .contains(&format!("content-length: {}\r\n", image.len()))
        );
        assert!(head.ends_with("\r\n\r\n"), "{head}");

        for path in [
            "/artwork/0123/normal",
            "/artwork/../config.json",
            "/",
            "/artwork/ab/huge",
        ] {
            let answer = ask(serving.clone(), &get(path.into())).await;
            assert!(
                answer.starts_with("HTTP/1.1 404 Not Found\r\n"),
                "{path}: {answer}"
            );
        }

        let failed = ask(
            serving.clone(),
            &get(format!("/artwork/{}/normal", name(&broken))),
        )
        .await;
        assert!(
            failed.starts_with("HTTP/1.1 502 Bad Gateway\r\n"),
            "{failed}"
        );
        assert!(
            failed
                .to_ascii_lowercase()
                .contains("cache-control: no-store\r\n")
        );

        let post = "POST /artwork/ab/normal HTTP/1.1\r\nHost: h\r\ncontent-length: 0\r\n\r\n";
        let answer = ask(serving.clone(), post).await;
        assert!(
            answer.starts_with("HTTP/1.1 405 Method Not Allowed\r\n"),
            "{answer}"
        );
        assert!(answer.to_ascii_lowercase().contains("allow: get, head\r\n"));

        // All slots are taken.
        let taken = serving
            .slots
            .clone()
            .acquire_many_owned(MAX_SERVED as u32)
            .await;
        let busy = ask(serving.clone(), &get(path)).await;
        assert!(
            busy.starts_with("HTTP/1.1 503 Service Unavailable\r\n"),
            "{busy}"
        );
        drop(taken);
    }

    #[test]
    fn a_base_that_is_set_applies_to_all_connections() {
        let local = "192.0.2.1:9090".parse().unwrap();
        let set = Serving::new(
            ArtworkStore::detached(),
            Some("https://nas.example/d".into()),
        );
        assert_eq!(
            &*set.base(false, Some("other:1"), local),
            "https://nas.example/d"
        );
        let unset = Serving::new(ArtworkStore::detached(), None);
        assert_eq!(
            &*unset.base(false, Some("other:1"), local),
            "http://other:1"
        );
    }

    mod properties {
        use proptest::prelude::*;
        use tokio::io::{AsyncWriteExt, duplex};

        use super::*;

        /// Reads the head of `input`, which the peer sends and then closes.
        fn read(input: Vec<u8>) -> Head {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .build()
                .unwrap();
            runtime.block_on(async move {
                let (mut client, mut server) = duplex(16 * 1024);
                client.write_all(&input).await.unwrap();
                drop(client);
                read_head(&mut server).await.unwrap()
            })
        }

        proptest! {
            /// Any bytes end in a head: never more than 8 KiB, and only what was sent.
            #[test]
            fn any_bytes_are_read_within_the_limit(
                input in proptest::collection::vec(any::<u8>(), 0..10 * 1024),
            ) {
                let head = read(input.clone());
                prop_assert!(head.bytes.len() <= MAX_HEAD);
                prop_assert!(input.starts_with(&head.bytes));
            }

            /// A complete request without `Upgrade: websocket` is HTTP, with its Host header,
            /// and its head is read to its end.
            #[test]
            fn a_complete_request_is_read(
                path in "/[a-z0-9/]{0,30}",
                host in "[a-z0-9.-]{1,20}(:[0-9]{1,5})?",
                websocket in any::<bool>(),
            ) {
                let upgrade = if websocket { "Upgrade: websocket\r\n" } else { "" };
                let request = format!("GET {path} HTTP/1.1\r\nHost: {host}\r\n{upgrade}\r\n");
                let head = read(request.clone().into_bytes());
                prop_assert_eq!(&head.bytes[..], request.as_bytes());
                prop_assert_eq!(head.http, !websocket);
                prop_assert_eq!(head.host.as_deref(), Some(host.as_str()));
            }
        }
    }
}
