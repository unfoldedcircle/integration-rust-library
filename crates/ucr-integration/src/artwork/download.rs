//! Downloads of images over http and https.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::Duration;

use bytes::{Bytes, BytesMut};
use reqwest::header::LOCATION;
use reqwest::redirect::Policy;
use tokio::sync::{OnceCell, Semaphore};
use tokio::time::{Instant, timeout_at};
use url::Url;

use super::image::ArtworkError;
use super::source::redacted;

/// The most bytes of a download.
const MAX_DOWNLOAD: usize = 8 * 1024 * 1024;
/// How long a download may take, its redirects and the wait for others included.
pub(crate) const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(10);
/// The most redirects of a download.
const MAX_REDIRECTS: usize = 5;
/// How many downloads run at a time.
const MAX_DOWNLOADS: usize = 4;

/// A download of an image with headers of the driver, such as a token. Needs the feature
/// `artwork-download`.
///
/// The headers are sent to the host and port of the URL only: a redirect to another one is
/// followed without them. A URL is never logged with its user information or query.
///
/// ```
/// use ucr_integration::artwork::ImageRequest;
///
/// let request = ImageRequest::new("https://192.0.2.5/cover.jpg")
///     .header("X-Token", "secret")
///     .accept_invalid_certs(true);
/// ```
#[derive(Clone)]
pub struct ImageRequest {
    url: String,
    headers: Vec<(String, String)>,
    accept_invalid_certs: bool,
}

impl ImageRequest {
    /// A request for the image at `url`, an http or https URL.
    pub fn new(url: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            headers: Vec::new(),
            accept_invalid_certs: false,
        }
    }

    /// Adds a header.
    #[must_use]
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.push((name.into(), value.into()));
        self
    }

    /// Accepts a certificate that is not valid, such as the self-signed one of a device. For
    /// this request only.
    #[must_use]
    pub fn accept_invalid_certs(mut self, accept: bool) -> Self {
        self.accept_invalid_certs = accept;
        self
    }

    pub(crate) fn url(&self) -> &str {
        &self.url
    }

    /// The same request for another URL: with the headers and the choice about certificates
    /// only if the URL has the origin of this one.
    pub(crate) fn at(&self, url: &Url) -> Self {
        let same = Url::parse(&self.url).is_ok_and(|own| own.origin() == url.origin());
        if same {
            Self {
                url: url.to_string(),
                ..self.clone()
            }
        } else {
            Self::new(url.as_str())
        }
    }

    /// Differs for another set of headers or another choice about certificates.
    pub(crate) fn variant(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        (&self.headers, self.accept_invalid_certs).hash(&mut hasher);
        hasher.finish()
    }
}

impl std::fmt::Debug for ImageRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Neither headers nor the secrets of the URL.
        f.debug_struct("ImageRequest")
            .field("url", &redacted(&self.url))
            .finish_non_exhaustive()
    }
}

/// Downloads images, a few at a time.
pub(crate) struct Downloader {
    slots: Semaphore,
    /// The client that checks certificates, and the one that does not. Created at the first
    /// download that needs them.
    checked: OnceCell<reqwest::Client>,
    unchecked: OnceCell<reqwest::Client>,
}

impl Downloader {
    pub(crate) fn new() -> Self {
        Self {
            slots: Semaphore::new(MAX_DOWNLOADS),
            checked: OnceCell::new(),
            unchecked: OnceCell::new(),
        }
    }

    /// The bytes at the URL of the request, within the limits.
    pub(crate) async fn get(&self, request: &ImageRequest) -> Result<Bytes, ArtworkError> {
        let url = Url::parse(&request.url).map_err(|_| ArtworkError::InvalidUrl)?;
        if !web(&url) {
            return Err(ArtworkError::InvalidUrl);
        }
        let deadline = Instant::now() + DOWNLOAD_TIMEOUT;
        let Ok(Ok(_slot)) = timeout_at(deadline, self.slots.acquire()).await else {
            return Err(ArtworkError::Busy);
        };
        timeout_at(deadline, self.follow(url, request))
            .await
            .map_err(|_| ArtworkError::Timeout)?
    }

    /// The client for a URL. An http URL gets the one that does not check certificates: there
    /// are none to check, and the other cannot be created on a system without root
    /// certificates.
    async fn client(&self, unchecked: bool, url: &Url) -> Result<&reqwest::Client, ArtworkError> {
        // Without a provider, reqwest would panic.
        if rustls::crypto::CryptoProvider::get_default().is_none() {
            let problem = "the driver installed no rustls crypto provider";
            return Err(ArtworkError::Download(format!(
                "{}: {problem}",
                redacted(url.as_str())
            )));
        }
        let unchecked = unchecked || url.scheme() == "http";
        let cell = if unchecked {
            &self.unchecked
        } else {
            &self.checked
        };
        cell.get_or_try_init(|| async {
            reqwest::Client::builder()
                .redirect(Policy::none())
                .tls_danger_accept_invalid_certs(unchecked)
                .build()
                .map_err(|error| download_error(url, &error))
        })
        .await
    }

    /// Downloads `url`, following redirects. The headers are dropped at a redirect to another
    /// origin.
    async fn follow(&self, mut url: Url, from: &ImageRequest) -> Result<Bytes, ArtworkError> {
        let origin = url.origin();
        let mut redirects = 0;
        loop {
            let client = self.client(from.accept_invalid_certs, &url).await?;
            let mut request = client.get(url.clone());
            if url.origin() == origin {
                for (name, value) in &from.headers {
                    request = request.header(name, value);
                }
            }
            let mut response = request
                .send()
                .await
                .map_err(|error| download_error(&url, &error))?;
            let status = response.status();
            if status.is_redirection() {
                let location = response.headers().get(LOCATION);
                let next = location
                    .and_then(|location| location.to_str().ok())
                    .and_then(|location| url.join(location).ok());
                if redirects == MAX_REDIRECTS {
                    let error = format!("{}: too many redirects", redacted(url.as_str()));
                    return Err(ArtworkError::Download(error));
                }
                match next {
                    Some(next) if web(&next) => url = next,
                    _ => return Err(ArtworkError::InvalidUrl),
                }
                redirects += 1;
                continue;
            }
            if !status.is_success() {
                return Err(ArtworkError::Status(status.as_u16()));
            }
            if response
                .content_length()
                .is_some_and(|length| length > MAX_DOWNLOAD as u64)
            {
                return Err(ArtworkError::TooLarge);
            }
            let mut body = BytesMut::new();
            while let Some(chunk) = response
                .chunk()
                .await
                .map_err(|error| download_error(&url, &error))?
            {
                if body.len() + chunk.len() > MAX_DOWNLOAD {
                    return Err(ArtworkError::TooLarge);
                }
                body.extend_from_slice(&chunk);
            }
            return Ok(body.freeze());
        }
    }
}

/// Whether the URL is an http or https URL with a host.
fn web(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https") && url.has_host()
}

/// The error of a download: the URL without its secrets, and the causes without the URL.
fn download_error(url: &Url, error: &reqwest::Error) -> ArtworkError {
    if error.is_timeout() {
        return ArtworkError::Timeout;
    }
    let mut text = redacted(url.as_str());
    let mut cause: Option<&dyn std::error::Error> = Some(error);
    while let Some(error) = cause {
        let message = match error.downcast_ref::<reqwest::Error>() {
            // Its text names the URL; the causes say what failed.
            Some(_) => None,
            None => Some(error.to_string()),
        };
        if let Some(message) = message {
            text.push_str(": ");
            text.push_str(&message);
        }
        cause = error.source();
    }
    ArtworkError::Download(text)
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::{Arc, Mutex};

    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpListener, TcpStream};

    use super::*;
    use crate::artwork::image::tests::jpeg;

    /// What the test server answers.
    pub(crate) enum Reply {
        Image(Bytes),
        Status(u16),
        Redirect(String),
        /// A body that does not end.
        Endless,
        /// A length over the limit.
        Huge,
        /// Nothing at all.
        Silent,
    }

    /// A request the test server received: its path and headers, the names in lower case.
    #[derive(Debug, Clone)]
    pub(crate) struct Received {
        pub(crate) path: String,
        pub(crate) headers: Vec<(String, String)>,
    }

    /// An HTTP server on a port of its own that answers with `reply` for each path.
    pub(crate) struct Server {
        pub(crate) url: String,
        pub(crate) received: Arc<Mutex<Vec<Received>>>,
    }

    impl Server {
        pub(crate) async fn start(reply: impl Fn(&str) -> Reply + Send + Sync + 'static) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let url = format!("http://{}", listener.local_addr().unwrap());
            let received = Arc::new(Mutex::new(Vec::new()));
            let reply = Arc::new(reply);
            let log = received.clone();
            tokio::spawn(async move {
                while let Ok((stream, _)) = listener.accept().await {
                    let (reply, log) = (reply.clone(), log.clone());
                    tokio::spawn(answer(stream, reply, log));
                }
            });
            Self { url, received }
        }

        pub(crate) fn paths(&self) -> Vec<String> {
            let received = self.received.lock().unwrap();
            received.iter().map(|r| r.path.clone()).collect()
        }
    }

    async fn answer(
        mut stream: TcpStream,
        reply: Arc<impl Fn(&str) -> Reply>,
        log: Arc<Mutex<Vec<Received>>>,
    ) {
        let mut head = Vec::new();
        while !head.ends_with(b"\r\n\r\n") {
            let mut byte = [0];
            if stream.read(&mut byte).await.unwrap_or(0) == 0 {
                return;
            }
            head.push(byte[0]);
        }
        let mut headers = [httparse::EMPTY_HEADER; 32];
        let mut request = httparse::Request::new(&mut headers);
        request.parse(&head).unwrap();
        let path = request.path.unwrap().to_owned();
        let headers = request.headers.iter().map(|header| {
            let value = String::from_utf8_lossy(header.value).into_owned();
            (header.name.to_ascii_lowercase(), value)
        });
        let headers = headers.collect();
        log.lock().unwrap().push(Received {
            path: path.clone(),
            headers,
        });
        let response = match reply(&path) {
            Reply::Image(bytes) => {
                let head = format!(
                    "HTTP/1.1 200 OK\r\ncontent-type: image/jpeg\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                    bytes.len()
                );
                [head.as_bytes(), &bytes].concat()
            }
            Reply::Status(code) => {
                format!("HTTP/1.1 {code} X\r\ncontent-length: 0\r\nconnection: close\r\n\r\n").into()
            }
            Reply::Redirect(location) => format!(
                "HTTP/1.1 302 Found\r\nlocation: {location}\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
            )
            .into(),
            Reply::Huge => b"HTTP/1.1 200 OK\r\ncontent-length: 9000000\r\n\r\n".to_vec(),
            Reply::Endless => {
                let head = b"HTTP/1.1 200 OK\r\nconnection: close\r\n\r\n";
                let _ = stream.write_all(head).await;
                let chunk = vec![0; 64 * 1024];
                while stream.write_all(&chunk).await.is_ok() {}
                return;
            }
            Reply::Silent => {
                std::future::pending::<()>().await;
                return;
            }
        };
        let _ = stream.write_all(&response).await;
        let _ = stream.shutdown().await;
    }

    /// The crypto provider downloads need.
    pub(crate) fn provider() {
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    }

    async fn get(url: &str) -> Result<Bytes, ArtworkError> {
        provider();
        Downloader::new().get(&ImageRequest::new(url)).await
    }

    #[tokio::test]
    async fn an_image_is_downloaded() {
        let server = Server::start(|_| Reply::Image(jpeg(10, 10))).await;
        let bytes = get(&format!("{}/cover.jpg", server.url)).await.unwrap();
        assert_eq!(bytes, jpeg(10, 10));
        assert_eq!(server.paths(), ["/cover.jpg"]);
    }

    #[tokio::test]
    async fn the_status_of_an_answer_without_an_image() {
        let server = Server::start(|_| Reply::Status(404)).await;
        let error = get(&format!("{}/cover.jpg", server.url)).await;
        assert_eq!(error, Err(ArtworkError::Status(404)));
    }

    #[tokio::test]
    async fn a_download_ends_at_8_mib() {
        for reply in [|_: &str| Reply::Endless, |_: &str| Reply::Huge] {
            let server = Server::start(reply).await;
            let error = get(&format!("{}/cover.jpg", server.url)).await;
            assert_eq!(error, Err(ArtworkError::TooLarge));
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_download_ends_after_10_seconds() {
        let server = Server::start(|_| Reply::Silent).await;
        let started = tokio::time::Instant::now();
        let error = get(&format!("{}/cover.jpg", server.url)).await;
        assert_eq!(error, Err(ArtworkError::Timeout));
        assert!(started.elapsed() >= DOWNLOAD_TIMEOUT);
    }

    #[tokio::test]
    async fn headers_stay_with_their_server() {
        let other = Server::start(|_| Reply::Image(jpeg(10, 10))).await;
        let to_other = format!("{}/elsewhere.jpg", other.url);
        let server = Server::start(move |path| match path {
            "/moved" => Reply::Redirect("/cover.jpg".into()),
            "/away" => Reply::Redirect(to_other.clone()),
            "/loop" => Reply::Redirect("/loop".into()),
            "/ftp" => Reply::Redirect("ftp://192.0.2.1/x".into()),
            _ => Reply::Image(jpeg(10, 10)),
        })
        .await;
        provider();
        let downloader = Downloader::new();
        let request = |path: &str| {
            ImageRequest::new(format!("{}{path}", server.url)).header("X-Token", "secret")
        };
        let token = |received: &Received| {
            let mut headers = received.headers.iter();
            headers.any(|(name, value)| name == "x-token" && value == "secret")
        };

        // The same server: the headers go along.
        downloader.get(&request("/moved")).await.unwrap();
        let received = server.received.lock().unwrap().clone();
        assert_eq!(received.len(), 2);
        assert!(received.iter().all(token));

        // Another server: not there.
        downloader.get(&request("/away")).await.unwrap();
        assert!(token(server.received.lock().unwrap().last().unwrap()));
        let elsewhere = other.received.lock().unwrap().clone();
        assert_eq!(elsewhere.len(), 1);
        assert!(!token(&elsewhere[0]));

        // At most 5 redirects, and only to web URLs.
        let error = downloader.get(&request("/loop")).await.unwrap_err();
        assert!(
            matches!(&error, ArtworkError::Download(text) if text.contains("too many redirects"))
        );
        let loops = server.paths().iter().filter(|p| *p == "/loop").count();
        assert_eq!(loops, MAX_REDIRECTS + 1);
        let error = downloader.get(&request("/ftp")).await;
        assert_eq!(error, Err(ArtworkError::InvalidUrl));
    }

    #[tokio::test]
    async fn invalid_urls() {
        for url in [
            "ftp://192.0.2.1/a.jpg",
            "/cover.jpg",
            "not a url",
            "file:///etc/hosts",
        ] {
            assert_eq!(get(url).await, Err(ArtworkError::InvalidUrl), "{url}");
        }
    }

    #[tokio::test]
    async fn errors_name_no_secrets() {
        // A port nobody listens on.
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        drop(listener);
        let error = get(&format!("http://user:pw@{addr}/cover.jpg?token=abc"))
            .await
            .unwrap_err();
        let text = error.to_string();
        assert!(text.contains(&format!("http://{addr}/cover.jpg")), "{text}");
        for secret in ["user", "pw", "token", "abc"] {
            assert!(!text.contains(secret), "{text}");
        }
        let request =
            ImageRequest::new("http://user:pw@host/c.jpg?token=abc").header("X-Token", "t");
        assert_eq!(
            format!("{request:?}"),
            r#"ImageRequest { url: "http://host/c.jpg", .. }"#
        );
    }

    #[tokio::test(start_paused = true)]
    async fn the_wait_for_other_downloads_counts() {
        let server = Server::start(|_| Reply::Silent).await;
        provider();
        let downloader = Downloader::new();
        let request = ImageRequest::new(format!("{}/cover.jpg", server.url));
        let _others = downloader.slots.acquire_many(MAX_DOWNLOADS as u32).await;
        let started = tokio::time::Instant::now();
        assert_eq!(downloader.get(&request).await, Err(ArtworkError::Busy));
        assert!(started.elapsed() < DOWNLOAD_TIMEOUT + Duration::from_secs(1));
        assert!(server.paths().is_empty());
    }

    #[tokio::test]
    async fn http_needs_no_root_certificates() {
        let server = Server::start(|_| Reply::Image(jpeg(10, 10))).await;
        provider();
        let downloader = Downloader::new();
        let request = ImageRequest::new(format!("{}/cover.jpg", server.url));
        downloader.get(&request).await.unwrap();
        // The client that loads them was not created, and https still checks certificates.
        assert!(downloader.checked.get().is_none());
        let url = Url::parse("https://192.0.2.1/cover.jpg").unwrap();
        let _ = downloader.client(false, &url).await;
        assert!(downloader.checked.get().is_some());
    }
}
