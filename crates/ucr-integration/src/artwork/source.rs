//! Where artwork comes from, and the names of artwork.

use std::fmt::Write;

use bytes::Bytes;
use sha2::{Digest, Sha256};
use url::Url;

#[cfg(feature = "artwork-download")]
use super::download::ImageRequest;
use super::image::{Image, PreferredSizes};

/// Changes all names when the files of the cache change their meaning.
const CACHE_VERSION: u8 = 1;

/// Where an image comes from: bytes, or with the feature `artwork-download` a URL or an
/// `ImageRequest`. Further sources can follow as fallbacks.
///
/// ```
/// use ucr_integration::artwork::ArtworkSource;
///
/// // An icon of the driver, such as `include_bytes!("icon.png")`.
/// static ICON: &[u8] = &[];
///
/// # fn example(cover: Vec<u8>) {
/// // The icon if the bytes of the device cannot be used.
/// let source = ArtworkSource::from(cover).with_key("track-1").or(ICON);
/// # }
/// ```
#[derive(Clone)]
pub struct ArtworkSource {
    /// Never empty: the source and its fallbacks, in order.
    pub(crate) items: Vec<Item>,
}

/// One source of an image.
#[derive(Clone)]
pub(crate) struct Item {
    pub(crate) origin: Origin,
    /// What names the image: the key of the driver, else the URL, else the hash of the bytes.
    pub(crate) key: String,
}

/// What an image is loaded from.
#[derive(Clone)]
pub(crate) enum Origin {
    #[cfg(feature = "artwork-download")]
    Request(ImageRequest),
    /// Bytes of the program, such as a bundled icon. Kept with the source at no cost.
    Static(&'static [u8]),
    Bytes(Bytes),
    /// Bytes that are no longer kept: the image is only in the cache, or in a load that runs.
    Dropped,
}

impl ArtworkSource {
    fn one(origin: Origin, key: String) -> Self {
        Self {
            items: vec![Item { origin, key }],
        }
    }

    fn bytes(origin: Origin, bytes: &[u8]) -> Self {
        Self::one(origin, format!("bytes:{}", hex(&Sha256::digest(bytes))))
    }

    /// Names the image with a key of the driver, such as the id of a track, instead of its URL
    /// or bytes. Use it when an image changes behind the same URL, and to find the image with
    /// [`ArtworkStore::cached`](super::ArtworkStore::cached). With fallbacks, it names the
    /// source added last.
    #[must_use]
    pub fn with_key(mut self, key: impl Into<String>) -> Self {
        if let Some(item) = self.items.last_mut() {
            item.key = format!("key:{}", key.into());
        }
        self
    }

    /// Adds a fallback: `other` is used if this source cannot be loaded.
    #[must_use]
    pub fn or(mut self, other: impl Into<ArtworkSource>) -> Self {
        self.items.extend(other.into().items);
        self
    }

    /// How many bytes of images it holds in memory.
    pub(crate) fn held(&self) -> usize {
        let held = self.items.iter().map(|item| match &item.origin {
            Origin::Bytes(bytes) => bytes.len(),
            _ => 0,
        });
        held.sum()
    }

    /// The source without the bytes the driver gave, which the cache holds once loaded.
    pub(crate) fn without_bytes(&self) -> Self {
        let items = self.items.iter().map(|item| Item {
            origin: match &item.origin {
                Origin::Bytes(_) => Origin::Dropped,
                other => other.clone(),
            },
            key: item.key.clone(),
        });
        Self {
            items: items.collect(),
        }
    }
}

impl std::fmt::Debug for ArtworkSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Neither keys nor URLs: they can contain tokens.
        let items = self.items.iter().map(|item| item.describe());
        f.debug_list().entries(items).finish()
    }
}

impl Item {
    /// What a download depends on besides its URL: the headers and whether the certificate is
    /// checked. Only to compare: a failure does not apply to a request that differs.
    pub(crate) fn variant(&self) -> u64 {
        match &self.origin {
            #[cfg(feature = "artwork-download")]
            Origin::Request(request) => request.variant(),
            _ => 0,
        }
    }

    /// What the source is, for a log: a URL without its secrets, or the length of bytes.
    pub(crate) fn describe(&self) -> String {
        match &self.origin {
            #[cfg(feature = "artwork-download")]
            Origin::Request(request) => redacted(request.url()),
            Origin::Static(bytes) => format!("{} bytes", bytes.len()),
            Origin::Bytes(bytes) => format!("{} bytes", bytes.len()),
            Origin::Dropped => "bytes".to_owned(),
        }
    }
}

impl From<Image> for ArtworkSource {
    fn from(image: Image) -> Self {
        Self::from(image.bytes().clone())
    }
}

impl From<Bytes> for ArtworkSource {
    fn from(bytes: Bytes) -> Self {
        Self::bytes(Origin::Bytes(bytes.clone()), &bytes)
    }
}

impl From<Vec<u8>> for ArtworkSource {
    fn from(bytes: Vec<u8>) -> Self {
        Self::from(Bytes::from(bytes))
    }
}

impl From<&'static [u8]> for ArtworkSource {
    fn from(bytes: &'static [u8]) -> Self {
        Self::bytes(Origin::Static(bytes), bytes)
    }
}

/// A URL. Needs the feature `artwork-download`.
#[cfg(feature = "artwork-download")]
impl From<&str> for ArtworkSource {
    fn from(url: &str) -> Self {
        Self::from(ImageRequest::new(url))
    }
}

/// A URL. Needs the feature `artwork-download`.
#[cfg(feature = "artwork-download")]
impl From<String> for ArtworkSource {
    fn from(url: String) -> Self {
        Self::from(ImageRequest::new(url))
    }
}

/// Needs the feature `artwork-download`.
#[cfg(feature = "artwork-download")]
impl From<ImageRequest> for ArtworkSource {
    fn from(request: ImageRequest) -> Self {
        let key = format!("url:{}", request.url());
        Self::one(Origin::Request(request), key)
    }
}

/// The name of the scope `scope` in the names of its artwork.
pub(crate) fn scope_name(scope: &str) -> String {
    hex(&Sha256::digest(scope.as_bytes()))
}

/// The name of artwork with these keys in a scope: letters and digits, and a `-` after the
/// name of the scope. It changes with the preferred size and the version of the cache.
pub(crate) fn name<'a>(scope: Option<&str>, keys: impl IntoIterator<Item = &'a str>) -> String {
    let normal = PreferredSizes::STANDARD.normal;
    let mut hash = Sha256::new();
    hash.update([CACHE_VERSION]);
    hash.update(normal.width.to_le_bytes());
    hash.update(normal.height.to_le_bytes());
    for key in keys {
        // With its length, so that two keys never read as one.
        hash.update((key.len() as u64).to_le_bytes());
        hash.update(key.as_bytes());
    }
    let key = hex(&hash.finalize());
    match scope {
        Some(scope) => format!("{scope}-{key}"),
        None => key,
    }
}

/// The first 128 bits of a hash, in hex.
fn hex(hash: &[u8]) -> String {
    hash.iter().take(16).fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

/// A URL without user information, query and fragment, for logs and errors.
pub(crate) fn redacted(url: &str) -> String {
    match Url::parse(url) {
        Ok(mut url) => {
            let _ = url.set_username("");
            let _ = url.set_password(None);
            url.set_query(None);
            url.set_fragment(None);
            url.into()
        }
        Err(_) => "an invalid URL".to_owned(),
    }
}

/// Completes the address of an image with the base URL of its server: `url` if it is an
/// absolute http or https URL, the scheme, host and port of `base` followed by `url` if it is a
/// path that starts with `/`, and `None` for anything else.
///
/// ```
/// use ucr_integration::artwork::absolute_url;
///
/// let base = "http://192.0.2.5:8123/base";
/// assert_eq!(
///     absolute_url(base, "/api/image/1?size=l").as_deref(),
///     Some("http://192.0.2.5:8123/api/image/1?size=l")
/// );
/// assert_eq!(
///     absolute_url(base, "https://images.example/1.jpg").as_deref(),
///     Some("https://images.example/1.jpg")
/// );
/// assert_eq!(absolute_url(base, "ftp://192.0.2.5/1.jpg"), None);
/// ```
pub fn absolute_url(base: &str, url: &str) -> Option<String> {
    let web = |url: &Url| matches!(url.scheme(), "http" | "https") && url.has_host();
    if let Ok(absolute) = Url::parse(url) {
        return web(&absolute).then(|| url.to_owned());
    }
    // A path of the server, not `//host/...`, which names another server.
    if !url.starts_with('/') || url.starts_with("//") {
        return None;
    }
    let base = Url::parse(base).ok().filter(web)?;
    // A backslash or a tab can make a path name another server as well.
    let joined = base.join(url).ok()?;
    (joined.origin() == base.origin()).then(|| joined.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(source: &ArtworkSource, scope: Option<&str>) -> String {
        name(scope, source.items.iter().map(|item| item.key.as_str()))
    }

    #[test]
    fn names_are_stable_and_differ_by_key() {
        let a = ArtworkSource::from(vec![1, 2, 3]);
        let b = ArtworkSource::from(Bytes::from_static(&[1, 2, 3]));
        assert_eq!(names(&a, None), names(&b, None));
        assert_eq!(names(&a, None).len(), 32);
        assert!(names(&a, None).chars().all(|c| c.is_ascii_hexdigit()));

        let other = ArtworkSource::from(vec![1, 2, 4]);
        assert_ne!(names(&a, None), names(&other, None));
        // A key replaces the bytes.
        let keyed = |bytes: Vec<u8>, key| names(&ArtworkSource::from(bytes).with_key(key), None);
        assert_eq!(keyed(vec![1], "track-1"), keyed(vec![2], "track-1"));
        assert_ne!(keyed(vec![1], "track-1"), keyed(vec![1], "track-2"));
        // Keys are kept apart.
        assert_ne!(
            name(None, ["key:ab", "key:c"]),
            name(None, ["key:a", "key:bc"])
        );
    }

    #[test]
    fn the_same_key_in_two_scopes() {
        let source = ArtworkSource::from(vec![1]).with_key("track-1");
        let one = names(&source, Some(&scope_name("device-1")));
        let two = names(&source, Some(&scope_name("device-2")));
        assert_ne!(one, two);
        let (scope, key) = one.split_once('-').unwrap();
        assert_eq!(scope, scope_name("device-1"));
        assert_eq!(key, names(&source, None));
    }

    #[test]
    fn fallbacks_are_part_of_the_name() {
        let cover = ArtworkSource::from(vec![1]);
        let icon: &'static [u8] = &[9];
        let with_icon = cover.clone().or(icon);
        assert_eq!(with_icon.items.len(), 2);
        assert_ne!(names(&with_icon, None), names(&cover, None));
        assert_ne!(
            names(&with_icon, None),
            names(&ArtworkSource::from(icon).or(cover.clone()), None)
        );
        // `with_key` names the source added last.
        let keyed = cover.or(icon).with_key("icon");
        assert_eq!(keyed.items[1].key, "key:icon");
        assert!(keyed.items[0].key.starts_with("bytes:"));
    }

    #[test]
    fn bytes_are_dropped_but_static_bytes_kept() {
        let icon: &'static [u8] = &[9];
        let source = ArtworkSource::from(vec![1]).or(icon);
        let kept = source.without_bytes();
        assert!(matches!(kept.items[0].origin, Origin::Dropped));
        assert!(matches!(kept.items[1].origin, Origin::Static(_)));
        assert_eq!(kept.items[0].key, source.items[0].key);
        assert_eq!(format!("{kept:?}"), r#"["bytes", "1 bytes"]"#);
    }

    #[test]
    fn a_path_never_names_another_server() {
        let base = "http://192.0.2.5:8123/base";
        for path in [
            "//evil.example/x.jpg",
            "/\\evil.example/x.jpg",
            "/\t/evil.example/x.jpg",
            "/\n\\evil.example/x.jpg",
        ] {
            assert_eq!(absolute_url(base, path), None, "{path:?}");
        }
    }

    #[test]
    fn urls_are_redacted() {
        assert_eq!(
            redacted("http://user:pw@host/cover.jpg?token=abc#x"),
            "http://host/cover.jpg"
        );
        assert_eq!(redacted("not a url"), "an invalid URL");
    }

    #[test]
    fn absolute_urls() {
        let base = "http://192.0.2.5:8123/base";
        let complete = |url| absolute_url(base, url);
        assert_eq!(
            complete("/api/image/1?size=l").as_deref(),
            Some("http://192.0.2.5:8123/api/image/1?size=l")
        );
        for url in ["https://images.example/1.jpg", "http://192.0.2.9/a b.jpg"] {
            assert_eq!(complete(url).as_deref(), Some(url));
        }
        for url in [
            "api/image/1",
            "//images.example/1.jpg",
            "ftp://192.0.2.5/1.jpg",
            "data:image/png;base64,AA==",
            "",
        ] {
            assert_eq!(complete(url), None, "{url}");
        }
        // The base must be a web URL.
        assert_eq!(absolute_url("192.0.2.5:8123", "/a.jpg"), None);
        assert_eq!(absolute_url("file:///tmp", "/a.jpg"), None);
    }
}
