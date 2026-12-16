//! Capabilities `artwork-delivery`, `artwork-images` and the artwork requests of
//! `websocket-server`, end to end.
#![cfg(feature = "artwork")]

mod common;

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use common::Driver;
use futures_util::{SinkExt, StreamExt};
use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, Rgb, RgbImage};
use serde_json::{Value, json};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{WebSocketStream, client_async};
use ucr_integration::artwork::{Artwork, ArtworkConfig, ArtworkSource};
use ucr_integration::entity::{
    CommandError, CommandHandler, EntityHandle, MediaPlayer, MediaPlayerFeature, MediaPlayerState,
    MediaPlayerUpdate,
};
use ucr_integration::media::{BrowseRequest, BrowseResult, MediaBrowser, MediaItem};
use ucr_integration::{IntegrationBuilder, IntegrationHandle};
use ucr_integration_testing::RemoteSimulator;

const TIMEOUT: Duration = Duration::from_secs(5);

/// A directory of its own for a test, removed at the end.
struct TestDir(PathBuf);

impl TestDir {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!(
            "ucr-integration-artwork-e2e-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        Self(std::env::temp_dir().join(name))
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A JPEG image in one color.
fn jpeg(width: u32, height: u32, color: u8) -> Vec<u8> {
    let pixels = RgbImage::from_pixel(width, height, Rgb([color, 30, 30]));
    let mut bytes = Vec::new();
    DynamicImage::ImageRgb8(pixels)
        .write_with_encoder(JpegEncoder::new_with_quality(&mut bytes, 90))
        .unwrap();
    bytes
}

/// A JPEG image of noise, which does not compress well.
fn noise(width: u32, height: u32, seed: u32) -> Vec<u8> {
    let mut seed = seed;
    let pixels = RgbImage::from_fn(width, height, |_, _| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        let [r, g, b, _] = seed.to_le_bytes();
        Rgb([r, g, b])
    });
    let mut bytes = Vec::new();
    DynamicImage::ImageRgb8(pixels)
        .write_with_encoder(JpegEncoder::new_with_quality(&mut bytes, 100))
        .unwrap();
    bytes
}

/// A media player whose media are the given items, each with its artwork.
#[derive(Clone, Default)]
struct Library {
    items: Arc<Vec<Artwork>>,
}

impl CommandHandler<MediaPlayer> for Library {
    async fn command(
        &self,
        _: &EntityHandle<MediaPlayer>,
        _: ucr_integration::entity::MediaPlayerCommand,
    ) -> Result<(), CommandError> {
        Ok(())
    }
}

impl MediaBrowser for Library {
    async fn browse(&self, request: BrowseRequest) -> Result<BrowseResult, CommandError> {
        let items = self.items.iter().enumerate();
        let page = items
            .skip(request.paging.offset())
            .take(request.paging.limit as usize);
        let albums = page.map(|(n, cover)| {
            MediaItem::new(format!("album-{n}"), format!("Album {n}"))
                .media_class("album")
                .playable()
                .artwork(cover)
        });
        let root = MediaItem::new("root", "Albums").items(albums);
        Ok(BrowseResult::new(root).total(self.items.len() as u32))
    }
}

/// The artwork settings of a test: the cache in its directory.
fn config(dir: &TestDir) -> ArtworkConfig {
    ArtworkConfig::new().cache_dir(dir.0.clone())
}

/// A driver with these artwork settings and a media player that has the items the function
/// makes.
async fn driver(
    config: ArtworkConfig,
    configure: impl FnOnce(IntegrationBuilder) -> IntegrationBuilder,
    items: impl FnOnce(&IntegrationHandle) -> Vec<Artwork>,
) -> (Driver, EntityHandle<MediaPlayer>) {
    let driver = Driver::start_with(|builder| configure(builder.artwork(config))).await;
    let library = Library {
        items: Arc::new(items(&driver.handle)),
    };
    let entity = MediaPlayer::entity("mp", "Living room")
        .with_features([MediaPlayerFeature::BrowseMedia])
        .with_attributes(MediaPlayerState::On);
    let player = driver.handle.add_media_player(entity, library).await;
    (driver, player.unwrap())
}

/// A Remote that subscribed to all entities and read their states.
async fn remote(addr: SocketAddr) -> RemoteSimulator {
    let mut remote = RemoteSimulator::connect(addr).await.unwrap();
    remote.request("subscribe_events", None).await.unwrap();
    remote.request("get_entity_states", None).await.unwrap();
    common::drain(&mut remote).await;
    remote
}

/// An answer of the driver to an HTTP request.
struct Answer {
    status: u16,
    /// The header lines, in lower case.
    head: String,
    body: Vec<u8>,
}

/// Sends an HTTP request with `method` for `url` over `stream` and reads the answer.
async fn exchange<S: AsyncRead + AsyncWrite + Unpin>(
    mut stream: S,
    method: &str,
    url: &str,
) -> Answer {
    let url = url::Url::parse(url).unwrap();
    let host = format!(
        "{}:{}",
        url.host_str().unwrap(),
        url.port_or_known_default().unwrap()
    );
    let request = format!("{method} {} HTTP/1.1\r\nHost: {host}\r\n\r\n", url.path());
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut answer = Vec::new();
    let read = stream.read_to_end(&mut answer);
    tokio::time::timeout(TIMEOUT, read).await.unwrap().unwrap();
    let end = answer.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    let head = String::from_utf8(answer[..end].to_vec())
        .unwrap()
        .to_ascii_lowercase();
    let status = head[9..12].parse().unwrap();
    Answer {
        status,
        head,
        body: answer[end + 4..].to_vec(),
    }
}

/// Requests `url` from the driver at `addr`, whatever host the URL names.
async fn get(addr: SocketAddr, url: &str) -> Answer {
    exchange(TcpStream::connect(addr).await.unwrap(), "GET", url).await
}

/// The URL of an image attribute, checked to be on `base`.
fn url_on(value: &Value, base: &str) -> String {
    let url = value.as_str().unwrap_or_default();
    assert!(url.starts_with(&format!("{base}/artwork/")), "{value}");
    url.to_owned()
}

/// A WebSocket connection that names `host` in its request, as through a port mapping or a
/// name of the machine.
async fn connect_as(addr: SocketAddr, host: &str) -> WebSocketStream<TcpStream> {
    let stream = TcpStream::connect(addr).await.unwrap();
    let (ws, _) = client_async(format!("ws://{host}/ws"), stream)
        .await
        .unwrap();
    ws
}

/// Subscribes over a WebSocket connection of its own and returns the entity states.
async fn states<S: AsyncRead + AsyncWrite + Unpin>(ws: &mut WebSocketStream<S>) -> Value {
    for (id, msg) in [(1, "subscribe_events"), (2, "get_entity_states")] {
        let request = json!({ "kind": "req", "id": id, "msg": msg, "msg_data": {} });
        ws.send(Message::text(request.to_string())).await.unwrap();
    }
    loop {
        let message = tokio::time::timeout(TIMEOUT, ws.next()).await.unwrap();
        let Message::Text(text) = message.unwrap().unwrap() else {
            continue;
        };
        let message: Value = serde_json::from_str(&text).unwrap();
        if message["msg"] == "entity_states" {
            return message["msg_data"].clone();
        }
    }
}

#[tokio::test]
async fn a_remote_downloads_the_artwork_it_receives_on_the_same_port() {
    let dir = TestDir::new();
    let (driver, player) = driver(config(&dir), |builder| builder, |_| Vec::new()).await;
    let mut remote = remote(driver.addr).await;

    let cover = driver
        .handle
        .artwork()
        .load(jpeg(800, 600, 1))
        .await
        .unwrap();
    let update = MediaPlayerUpdate::new().title("So What").artwork(&cover);
    player.update(update).await.unwrap();
    let change = remote.expect_event("entity_change").await.unwrap();
    let attributes = &change["msg_data"]["attributes"];
    assert_eq!(attributes["media_title"], "So What");
    let url = url_on(
        &attributes["media_image_url"],
        &format!("http://{}", driver.addr),
    );
    // Only the normal size by default.
    assert!(
        attributes.get("media_image_url_small").is_none(),
        "{attributes}"
    );

    let answer = get(driver.addr, &url).await;
    assert_eq!(answer.status, 200);
    assert!(
        answer.head.contains("content-type: image/jpeg"),
        "{}",
        answer.head
    );
    assert!(answer.head.contains("cache-control: public, max-age=86400"));
    let image = image::load_from_memory(&answer.body).unwrap();
    assert_eq!((image.width(), image.height()), (480, 360));
    let head = exchange(TcpStream::connect(driver.addr).await.unwrap(), "HEAD", &url).await;
    assert_eq!((head.status, head.body.len()), (200, 0));

    // The WebSocket connection is still served, and the same artwork sends nothing.
    let version = remote.request("get_driver_version", None).await.unwrap();
    assert_eq!(version["code"], 200);
    player
        .update(MediaPlayerUpdate::new().artwork(&cover))
        .await
        .unwrap();
    remote
        .expect_silence(Duration::from_millis(200))
        .await
        .unwrap();

    // A value of the driver is sent as it is.
    let own = "http://192.0.2.5/cover.jpg?t=1";
    player
        .update(MediaPlayerUpdate::new().image_url(own))
        .await
        .unwrap();
    let change = remote.expect_event("entity_change").await.unwrap();
    assert_eq!(change["msg_data"]["attributes"]["media_image_url"], own);

    // A WebSocket on an artwork path.
    let path = url.replacen("http://", "ws://", 1);
    let stream = TcpStream::connect(driver.addr).await.unwrap();
    let (mut ws, _) = client_async(path, stream).await.unwrap();
    assert!(states(&mut ws).await.is_array());
}

#[tokio::test]
async fn each_remote_gets_the_address_it_is_connected_to() {
    let dir = TestDir::new();
    let (driver, player) = driver(config(&dir), |builder| builder, |_| Vec::new()).await;
    let cover = driver.handle.artwork().load(jpeg(10, 10, 2)).await.unwrap();
    player
        .update(MediaPlayerUpdate::new().artwork(&cover))
        .await
        .unwrap();

    let mut local = connect_as(driver.addr, &driver.addr.to_string()).await;
    let image = &states(&mut local).await[0]["attributes"]["media_image_url"];
    let url = url_on(image, &format!("http://{}", driver.addr));
    // Through a port mapping, or a name of the machine.
    let mut mapped = connect_as(driver.addr, "nas.example:19090").await;
    let image = &states(&mut mapped).await[0]["attributes"]["media_image_url"];
    let mapped_url = url_on(image, "http://nas.example:19090");
    assert_eq!(
        url.split_once("/artwork/").unwrap().1,
        mapped_url.split_once("/artwork/").unwrap().1
    );
    assert_eq!(get(driver.addr, &mapped_url).await.status, 200);

    // A new connection through another address: the URL follows it.
    drop(mapped);
    let mut other = connect_as(driver.addr, "192.0.2.10:9999").await;
    let image = &states(&mut other).await[0]["attributes"]["media_image_url"];
    url_on(image, "http://192.0.2.10:9999");
}

#[tokio::test]
async fn a_base_that_is_set_is_used_for_all_remotes() {
    let dir = TestDir::new();
    let config = config(&dir).base_url("https://nas.example:8443/driver/");
    let (driver, player) = driver(config, |builder| builder, |_| Vec::new()).await;
    let cover = driver.handle.artwork().load(jpeg(10, 10, 3)).await.unwrap();
    player
        .update(MediaPlayerUpdate::new().artwork(&cover))
        .await
        .unwrap();
    for host in [driver.addr.to_string(), "192.0.2.10:9999".to_owned()] {
        let mut ws = connect_as(driver.addr, &host).await;
        let image = &states(&mut ws).await[0]["attributes"]["media_image_url"];
        let url = url_on(image, "https://nas.example:8443/driver");
        // A proxy that keeps the path of the base.
        assert_eq!(
            get(driver.addr, &url.replacen("https://", "http://", 1))
                .await
                .status,
            200
        );
    }
}

#[tokio::test]
async fn the_url_stays_the_same_after_a_restart() {
    let dir = TestDir::new();
    let (first, player) = driver(config(&dir), |builder| builder, |_| Vec::new()).await;
    let cover = first.handle.artwork().load(jpeg(10, 10, 4)).await.unwrap();
    player
        .update(MediaPlayerUpdate::new().artwork(&cover))
        .await
        .unwrap();
    let mut ws = connect_as(first.addr, "192.0.2.10:9090").await;
    let before = states(&mut ws).await[0]["attributes"]["media_image_url"].clone();
    drop(ws);
    first.shutdown().await.unwrap();

    let (second, player) = driver(config(&dir), |builder| builder, |_| Vec::new()).await;
    let cover = second.handle.artwork().load(jpeg(10, 10, 4)).await.unwrap();
    player
        .update(MediaPlayerUpdate::new().artwork(&cover))
        .await
        .unwrap();
    let mut ws = connect_as(second.addr, "192.0.2.10:9090").await;
    let after = states(&mut ws).await[0]["attributes"]["media_image_url"].clone();
    assert_eq!(before, after);
}

#[tokio::test]
async fn a_page_of_deferred_artwork_is_answered_at_once() {
    let dir = TestDir::new();
    let items = |handle: &IntegrationHandle| {
        let artwork = handle.artwork();
        let covers =
            (0..50).map(|n| ArtworkSource::from(jpeg(600, 600, n)).with_key(format!("album-{n}")));
        covers.map(|cover| artwork.defer(cover)).collect()
    };
    let (driver, _player) = driver(config(&dir), |builder| builder, items).await;
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();
    let browse = json!({ "entity_id": "mp", "paging": { "page": 1, "limit": 50 } });
    let page = remote.request("browse_media", Some(browse)).await.unwrap();
    let items = page["msg_data"]["media"]["items"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(items.len(), 50);
    // Nothing was loaded yet.
    assert_eq!(
        std::fs::read_dir(&dir.0)
            .map(|files| files.count())
            .unwrap_or(0),
        0
    );

    let url = url_on(&items[7]["thumbnail"], &format!("http://{}", driver.addr));
    let answer = get(driver.addr, &url).await;
    assert_eq!(answer.status, 200);
    let image = image::load_from_memory(&answer.body).unwrap();
    assert_eq!((image.width(), image.height()), (480, 480));
    assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 1);
}

#[tokio::test]
async fn the_image_of_a_player_stays_while_the_cache_fills() {
    let dir = TestDir::new();
    let config = config(&dir).cache_size_mb(1);
    let (driver, player) = driver(config, |builder| builder, |_| Vec::new()).await;
    let mut remote = remote(driver.addr).await;
    let artwork = driver.handle.artwork();
    let cover = artwork.load(noise(300, 300, 1)).await.unwrap();
    player
        .update(MediaPlayerUpdate::new().artwork(&cover))
        .await
        .unwrap();
    // Reported: the driver knows that the image is in use.
    let change = remote.expect_event("entity_change").await.unwrap();
    let url = url_on(
        &change["msg_data"]["attributes"]["media_image_url"],
        &format!("http://{}", driver.addr),
    );
    // Many more images than fit.
    let mut total = 0;
    for seed in 2..40 {
        let image = noise(300, 300, seed);
        total += image.len();
        artwork.load(image).await.unwrap();
    }
    assert!(total > 3_000_000, "{total}");
    let size: u64 = std::fs::read_dir(&dir.0)
        .unwrap()
        .map(|file| file.unwrap().metadata().unwrap().len())
        .sum();
    assert!(size <= 1_000_000, "{size}");
    assert_eq!(get(driver.addr, &url).await.status, 200);
}

#[tokio::test(start_paused = true)]
async fn a_client_that_sends_nothing_is_dropped_after_10_seconds() {
    let dir = TestDir::new();
    let (driver, _player) = driver(config(&dir), |builder| builder, |_| Vec::new()).await;
    let started = tokio::time::Instant::now();
    let mut silent = TcpStream::connect(driver.addr).await.unwrap();
    let mut buffer = [0; 16];
    assert_eq!(silent.read(&mut buffer).await.unwrap_or(0), 0);
    assert!(started.elapsed() >= Duration::from_secs(10));
    assert!(started.elapsed() < Duration::from_secs(11));
}

#[cfg(feature = "artwork-download")]
mod download {
    use tokio::net::TcpListener;
    use ucr_integration::artwork::{ArtworkError, ImageRequest};

    use super::*;

    /// A server that takes requests and never answers. Returns its address and how many
    /// requests arrived.
    async fn silent_server() -> (SocketAddr, Arc<AtomicU32>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let count = Arc::new(AtomicU32::new(0));
        let counted = count.clone();
        tokio::spawn(async move {
            let mut held = Vec::new();
            while let Ok((mut stream, _)) = listener.accept().await {
                let mut byte = [0];
                let _ = stream.read(&mut byte).await;
                counted.fetch_add(1, Ordering::Relaxed);
                held.push(stream);
            }
        });
        (addr, count)
    }

    fn provider() {
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    }

    /// A driver whose media are 20 covers from a server that does not answer.
    async fn slow_driver(
        dir: &TestDir,
        configure: impl FnOnce(IntegrationBuilder) -> IntegrationBuilder,
    ) -> (Driver, Vec<String>, Arc<AtomicU32>) {
        provider();
        let (server, count) = silent_server().await;
        let items = |handle: &IntegrationHandle| {
            let urls = (0..20).map(|n| format!("http://{server}/{n}.jpg"));
            urls.map(|url| handle.artwork().defer(url)).collect()
        };
        let (driver, _) = driver(config(dir), configure, items).await;
        let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();
        let browse = json!({ "entity_id": "mp", "paging": { "page": 1, "limit": 20 } });
        let page = remote.request("browse_media", Some(browse)).await.unwrap();
        let items = page["msg_data"]["media"]["items"].as_array().unwrap();
        let urls = items
            .iter()
            .map(|item| item["thumbnail"].as_str().unwrap().to_owned());
        (driver, urls.collect(), count)
    }

    /// Sends a request for `url` and keeps the connection, without reading.
    async fn request(addr: SocketAddr, url: &str) -> TcpStream {
        let mut stream = TcpStream::connect(addr).await.unwrap();
        let path = url.split_once("/artwork/").unwrap().1;
        let request = format!("GET /artwork/{path} HTTP/1.1\r\nHost: h\r\n\r\n");
        stream.write_all(request.as_bytes()).await.unwrap();
        stream
    }

    #[tokio::test]
    async fn downloads_take_no_place_of_a_remote() {
        let dir = TestDir::new();
        let (driver, urls, count) = slow_driver(&dir, |builder| builder.max_connections(2)).await;
        let _slow = request(driver.addr, &urls[0]).await;
        // The request was recognised: it reached the source of the image.
        while count.load(Ordering::Relaxed) == 0 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        let mut first = RemoteSimulator::connect(driver.addr).await.unwrap();
        let mut second = RemoteSimulator::connect(driver.addr).await.unwrap();
        for remote in [&mut first, &mut second] {
            let version = remote.request("get_driver_version", None).await.unwrap();
            assert_eq!(version["code"], 200);
        }
        driver.shutdown().await.unwrap();
    }

    #[tokio::test]
    async fn a_download_over_the_limit_is_answered_with_503() {
        let dir = TestDir::new();
        let (driver, urls, _) = slow_driver(&dir, |builder| builder).await;
        let mut slow = Vec::new();
        for url in &urls[..8] {
            slow.push(request(driver.addr, url).await);
        }
        // A Remote is still served.
        let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();
        assert_eq!(
            remote.request("get_driver_version", None).await.unwrap()["code"],
            200
        );
        // Once the 8 requests are served, the next one gets 503.
        let mut busy = None;
        for url in &urls[8..] {
            let mut stream = request(driver.addr, url).await;
            let mut answer = Vec::new();
            let read =
                tokio::time::timeout(Duration::from_millis(500), stream.read_to_end(&mut answer));
            if read.await.is_ok() {
                busy = Some(String::from_utf8_lossy(&answer).into_owned());
                break;
            }
            slow.push(stream);
        }
        let busy = busy.expect("a request gets an answer");
        assert!(
            busy.starts_with("HTTP/1.1 503 Service Unavailable\r\n"),
            "{busy}"
        );
        // Requests that are served end with the driver.
        driver.shutdown().await.unwrap();
    }

    #[cfg(feature = "tls")]
    #[tokio::test]
    async fn artwork_over_https_needs_a_valid_certificate_or_the_choice_to_accept_it() {
        use rustls::pki_types::{CertificateDer, ServerName};
        use rustls::{ClientConfig, RootCertStore};
        use tokio_rustls::TlsConnector;
        use ucr_integration::TlsConfig;

        provider();
        let key = rcgen::KeyPair::generate().unwrap();
        let params = rcgen::CertificateParams::new(vec!["localhost".to_owned()]).unwrap();
        let certificate = params.self_signed(&key).unwrap();
        let tls = TlsConfig::from_pem(certificate.pem(), key.serialize_pem()).unwrap();
        let dir = TestDir::new();
        let secure =
            |builder: IntegrationBuilder| builder.listen_tls_only(([127, 0, 0, 1], 0), tls);
        let (driver, player) = driver(config(&dir), secure, |_| Vec::new()).await;
        let cover = driver.handle.artwork().load(jpeg(10, 10, 5)).await.unwrap();
        player
            .update(MediaPlayerUpdate::new().artwork(&cover))
            .await
            .unwrap();

        // A Remote that trusts the certificate.
        let mut roots = RootCertStore::empty();
        roots
            .add(CertificateDer::from(certificate.der().to_vec()))
            .unwrap();
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let client = ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_root_certificates(roots)
            .with_no_client_auth();
        let stream = TcpStream::connect(driver.addr).await.unwrap();
        let name = ServerName::try_from("localhost").unwrap();
        let stream = TlsConnector::from(Arc::new(client))
            .connect(name, stream)
            .await
            .unwrap();
        let host = format!("localhost:{}", driver.addr.port());
        let (mut ws, _) = client_async(format!("wss://{host}/ws"), stream)
            .await
            .unwrap();
        let image = &states(&mut ws).await[0]["attributes"]["media_image_url"];
        let url = url_on(image, &format!("https://{host}"));

        // The certificate is self-signed: refused unless the request accepts it.
        let artwork = driver.handle.artwork();
        let refused = artwork.fetch(ImageRequest::new(&url)).await;
        assert!(
            matches!(refused, Err(ArtworkError::Download(_))),
            "{refused:?}"
        );
        let accepted = artwork
            .fetch(ImageRequest::new(&url).accept_invalid_certs(true))
            .await;
        assert_eq!(accepted.unwrap().size().width, 10);
        let refused = artwork.fetch(ImageRequest::new(&url)).await;
        assert!(
            matches!(refused, Err(ArtworkError::Download(_))),
            "{refused:?}"
        );
    }
}
