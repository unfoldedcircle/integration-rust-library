//! Artwork of media players and media items: loaded, scaled and cached by the library, and
//! served to the Remotes on the port of the driver. Needs the feature `artwork`; downloads from
//! URLs need `artwork-download`.
//!
//! This is opt-in: a URL or data URI the driver sets with
//! [`MediaPlayerUpdate::image_url`](crate::entity::MediaPlayerUpdate::image_url) or
//! [`MediaItem::thumbnail`](crate::media::MediaItem::thumbnail) is sent as it is, and never
//! downloaded or changed.
//!
//! ```no_run
//! use ucr_integration::entity::{EntityHandle, MediaPlayer, MediaPlayerUpdate};
//!
//! # async fn example(
//! #     integration: ucr_integration::IntegrationHandle,
//! #     player: EntityHandle<MediaPlayer>,
//! #     cover: Vec<u8>,
//! # ) -> Result<(), Box<dyn std::error::Error>> {
//! // The device sends the bytes of the cover.
//! let cover = integration.artwork().load(cover).await?;
//! player
//!     .update(MediaPlayerUpdate::new().title("So What").artwork(&cover))
//!     .await?;
//! # Ok(())
//! # }
//! ```
//!
//! Images are public: a Remote downloads them without the token of the driver, so anyone who
//! can reach the driver and knows the URL of an image can read it. The chapter "Artwork" of the
//! book says which way to choose.

mod cache;
mod delivery;
#[cfg(feature = "artwork-download")]
mod download;
mod image;
mod player;
#[cfg(feature = "artwork-download")]
mod size;
mod source;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use bytes::Bytes;
use futures_util::FutureExt;
use futures_util::future::{BoxFuture, Shared};
use tokio::sync::Semaphore;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;
#[cfg(feature = "artwork-download")]
use tracing::debug;
use tracing::warn;

use self::cache::Cache;
pub use self::delivery::Artwork;
pub(crate) use self::delivery::{
    Form, Size, check_base, complete, connection_base, names_in, parse_path,
};
#[cfg(feature = "artwork-download")]
pub use self::download::ImageRequest;
pub use self::image::{ArtworkError, Image, ImageFormat, ImageSize, PreferredSizes};
pub use self::player::PlayerArtwork;
#[cfg(feature = "artwork-download")]
pub use self::size::{SizeRule, Url};
use self::source::Origin;
pub(crate) use self::source::redacted;
pub use self::source::{ArtworkSource, absolute_url};
use crate::Error;
use crate::entity::{EntityHandle, MediaPlayer};

/// The size of the cache on disk if neither the driver nor the environment sets one, in MB.
const DEFAULT_CACHE_MB: u32 = 100;
/// How many sources are remembered, besides those of artwork in use.
const MAX_SOURCES: usize = 1000;
/// How many bytes of deferred images are kept in memory until they are loaded.
const MAX_HELD: usize = 16 * 1024 * 1024;
/// How many requests of Remotes load their image at a time.
const MAX_LOADING: usize = 8;
/// How many failed sources are remembered.
const MAX_FAILURES: usize = 256;
/// How long a failed source is not loaded again.
const FAILURE_TIME: Duration = Duration::from_secs(60);

/// How a Remote gets the artwork the driver reports.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum ArtworkDelivery {
    /// The library chooses: today always a URL on the port of the driver. An image that does
    /// not fit in the cache is sent as base64.
    #[default]
    Automatic,
    /// A base64 data URI of the image in the message, for a proxy that passes only WebSocket.
    /// Only the normal size is sent. An image that is over 128 KiB also as a JPEG image cannot
    /// be loaded, and deferred artwork is not sent at all.
    Embedded,
}

/// The settings of artwork. Optional: without it the defaults apply. See
/// [`IntegrationBuilder::artwork`](crate::IntegrationBuilder::artwork).
///
/// ```
/// use ucr_integration::artwork::ArtworkConfig;
///
/// let config = ArtworkConfig::new().all_sizes(true).cache_size_mb(20);
/// ```
#[derive(Debug, Clone, Default)]
pub struct ArtworkConfig {
    delivery: ArtworkDelivery,
    base_url: Option<String>,
    all_sizes: bool,
    cache_dir: Option<PathBuf>,
    cache_size_mb: Option<u32>,
    #[cfg(feature = "artwork-download")]
    size_rules: size::SizeRules,
}

impl ArtworkConfig {
    /// The defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets how a Remote gets the artwork. The default is [`ArtworkDelivery::Automatic`].
    #[must_use]
    pub fn delivery(mut self, delivery: ArtworkDelivery) -> Self {
        self.delivery = delivery;
        self
    }

    /// Sets the start of all artwork URLs, such as `https://nas.example:8443/driver` for a
    /// driver behind a reverse proxy: an http or https URL with a host, and optionally a port
    /// and a path. By default each Remote gets URLs with the address it is connected to. The
    /// environment variable `UC_ARTWORK_BASE_URL` overrides it.
    /// [`bind`](crate::IntegrationBuilder::bind) refuses a base of another form.
    #[must_use]
    pub fn base_url(mut self, url: impl Into<String>) -> Self {
        self.base_url = Some(url.into());
        self
    }

    /// Sets whether artwork of a media player also sets its small, medium and large image. Off
    /// by default: the Remote shows the normal one. Base64 is never sent more than once.
    #[must_use]
    pub fn all_sizes(mut self, all: bool) -> Self {
        self.all_sizes = all;
        self
    }

    /// Sets the directory of the cache. The default is `artwork` in the
    /// [data directory](crate::config::data_dir).
    #[must_use]
    pub fn cache_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.cache_dir = Some(dir.into());
        self
    }

    /// Sets the most the images in the cache may take, in units of 1,000,000 bytes; 0 keeps at
    /// most 8 MiB of them in memory instead. The default is 100. The environment variable
    /// `UC_ARTWORK_CACHE_SIZE_MB` overrides it.
    #[must_use]
    pub fn cache_size_mb(mut self, megabytes: u32) -> Self {
        self.cache_size_mb = Some(megabytes);
        self
    }

    /// Adds a rule that asks a server for an image at the size the library needs. The rules of
    /// the driver run before the built-in ones, in the order they were added. See
    /// [`SizeRule`]. Needs the feature `artwork-download`.
    #[cfg(feature = "artwork-download")]
    #[must_use]
    pub fn size_rule(mut self, rule: impl SizeRule) -> Self {
        self.size_rules.driver.push(Arc::new(rule));
        self
    }

    /// Sets whether the built-in size rules apply: Plex, Jellyfin and Emby, Google's image
    /// servers and YouTube thumbnails. On by default. See [`SizeRule`]. Needs the feature
    /// `artwork-download`.
    #[cfg(feature = "artwork-download")]
    #[must_use]
    pub fn builtin_size_rules(mut self, on: bool) -> Self {
        self.size_rules.builtin = on;
        self
    }

    /// The settings with those of the environment, which rank above the code, and the base of
    /// the URLs if one is set.
    pub(crate) fn resolve(
        self,
        cache_size_mb: Option<u32>,
        base_url: Option<String>,
    ) -> Result<(Settings, Option<String>), Error> {
        let base = match (base_url, self.base_url) {
            // Checked when the environment was read.
            (Some(base), _) => Some(base),
            (None, Some(base)) => Some(check_base(&base).ok_or_else(|| {
                Error::InvalidSetting(
                    "the artwork base URL must be an http or https URL with a host, without user \
                     information, query and fragment"
                        .into(),
                )
            })?),
            (None, None) => None,
        };
        let megabytes = cache_size_mb
            .or(self.cache_size_mb)
            .unwrap_or(DEFAULT_CACHE_MB);
        let dir = self
            .cache_dir
            .unwrap_or_else(|| crate::config::data_dir().join("artwork"));
        let settings = Settings {
            delivery: self.delivery,
            all_sizes: self.all_sizes,
            dir: Some(dir),
            limit: u64::from(megabytes) * 1_000_000,
            #[cfg(feature = "artwork-download")]
            size_rules: self.size_rules,
        };
        Ok((settings, base))
    }
}

/// The settings a store works with.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Settings {
    delivery: ArtworkDelivery,
    all_sizes: bool,
    dir: Option<PathBuf>,
    /// Bytes.
    limit: u64,
    #[cfg(feature = "artwork-download")]
    size_rules: size::SizeRules,
}

/// Loads, scales and caches the artwork of a driver. Get it from
/// [`IntegrationHandle::artwork`](crate::IntegrationHandle::artwork); it is cheap to clone.
///
/// A store loads an image once: a source with the same key gives the cached image, also after
/// a restart. The key is the one set with [`ArtworkSource::with_key`], else the URL, else the
/// bytes. An image that changes behind the same URL needs a key, such as the id of the track.
///
/// `defer`, `scoped`, `for_player` and `preferred_sizes` do no I/O. Everything that can touch a
/// file or the network is `async`.
#[derive(Clone)]
pub struct ArtworkStore {
    inner: Arc<Inner>,
    /// The name of the scope in the names of its artwork.
    scope: Option<Arc<str>>,
}

struct Inner {
    delivery: ArtworkDelivery,
    all_sizes: bool,
    cache: Cache,
    state: Mutex<State>,
    loads: Mutex<HashMap<String, Load>>,
    /// Counts the calls of `clear`.
    cleared: AtomicU64,
    /// The requests of Remotes that may still load their image.
    loading: Semaphore,
    /// Ends the loads when the driver stops.
    stop: CancellationToken,
    /// Whether the warning about deferred artwork and base64 was logged.
    warned_deferred: AtomicBool,
    #[cfg(feature = "artwork-download")]
    downloader: download::Downloader,
    #[cfg(feature = "artwork-download")]
    size_rules: size::SizeRules,
}

#[derive(Default)]
struct State {
    /// How many entities report the artwork of a name.
    in_use: HashMap<String, usize>,
    /// The sources of artwork, by name.
    sources: HashMap<String, Remembered>,
    /// Sources that failed, by the name of the source.
    failures: HashMap<String, Failure>,
    /// Counts the uses of sources.
    tick: u64,
}

struct Failure {
    error: ArtworkError,
    at: Instant,
    /// The variant of the source that failed.
    variant: u64,
}

struct Remembered {
    source: ArtworkSource,
    scope: Option<Arc<str>>,
    used: u64,
}

/// A load that runs on a task of its own: callers share it, and dropping one does not end it.
struct Load {
    id: u64,
    result: Shared<BoxFuture<'static, Result<Loaded, ArtworkError>>>,
    cancel: CancellationToken,
}

/// An image in the normal size, and whether the cache keeps it.
#[derive(Clone)]
struct Loaded {
    image: Image,
    kept: bool,
}

/// What a request for artwork gets.
pub(crate) enum Served {
    /// The image; `cacheable`: not a fallback for a failed source.
    Image {
        image: Image,
        cacheable: bool,
    },
    NotFound,
    Failed,
    /// Too many requests are loading their image.
    Busy,
}

/// Whether the original URL is loaded after the request at the size failed with `error`: not if
/// the server did not answer, nor if nothing is known about it.
#[cfg(feature = "artwork-download")]
fn falls_back(error: &ArtworkError) -> bool {
    !matches!(error, ArtworkError::Timeout | ArtworkError::Busy)
}

/// The image in the normal size.
async fn fit(bytes: Bytes) -> Result<Image, ArtworkError> {
    Image::from_bytes(bytes)?
        .fit(Size::Normal.dimensions())
        .await
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    // The data stays consistent: no code that changes it can panic.
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn cleared() -> ArtworkError {
    ArtworkError::Cleared
}

fn not_cached() -> ArtworkError {
    ArtworkError::Storage("the image is no longer cached".into())
}

impl ArtworkStore {
    pub(crate) fn new(settings: Settings, stop: CancellationToken) -> Self {
        let inner = Inner {
            delivery: settings.delivery,
            all_sizes: settings.all_sizes,
            cache: Cache::new(settings.dir, settings.limit),
            state: Mutex::default(),
            loads: Mutex::default(),
            cleared: AtomicU64::new(0),
            loading: Semaphore::new(MAX_LOADING),
            stop,
            warned_deferred: AtomicBool::new(false),
            #[cfg(feature = "artwork-download")]
            downloader: download::Downloader::new(),
            #[cfg(feature = "artwork-download")]
            size_rules: settings.size_rules,
        };
        Self {
            inner: Arc::new(inner),
            scope: None,
        }
    }

    /// A store with the defaults that keeps its images in memory, for handles of no running
    /// driver.
    pub(crate) fn detached() -> Self {
        let settings = Settings {
            delivery: ArtworkDelivery::Automatic,
            all_sizes: false,
            dir: None,
            limit: 0,
            #[cfg(feature = "artwork-download")]
            size_rules: size::SizeRules::default(),
        };
        Self::new(settings, CancellationToken::new())
    }

    /// Loads an image: from the cache if it is there, else from its source, scaled to the
    /// preferred size and kept in the cache. With fallbacks, the first source that loads is
    /// used. Several loads of the same source at a time load it once, and a source that failed
    /// is not loaded again for a minute: the same error is returned.
    ///
    /// A download ends after 10 seconds, or at 8 MiB. With the feature `artwork-download`, a URL
    /// that a `SizeRule` knows is first requested at the preferred size, and at its original
    /// URL if that fails. An image that does not fit in the cache is not kept and is sent as
    /// base64, with a warning.
    ///
    /// # Errors
    ///
    /// Why the last source could not be loaded. No attribute is changed.
    /// [`ArtworkError::TooLarge`] also if the image must be sent as base64 and is over 128 KiB
    /// even as a JPEG image, and [`ArtworkError::Cleared`] if a
    /// [`clear`](Self::clear) or the stop of the driver ended the load.
    pub async fn load(&self, source: impl Into<ArtworkSource>) -> Result<Artwork, ArtworkError> {
        let source = source.into();
        let name = self.name_of(&source);
        self.remember(&name, source.without_bytes());
        let (loaded, _) = self.load_items(&source).await?;
        self.artwork(&name, loaded).await
    }

    /// Artwork for a source without loading it: it is loaded when a Remote requests it. For
    /// the thumbnails of media items, so that a page of items is answered at once. No I/O.
    ///
    /// The 1000 most recently used sources are remembered, and those of artwork in use; a
    /// Remote that requests artwork whose source was forgotten gets nothing. Bytes are kept in
    /// memory until they are loaded, at most 16 MiB of all images. Deferred artwork has no base64 form: with
    /// [`ArtworkDelivery::Embedded`] it is not sent.
    pub fn defer(&self, source: impl Into<ArtworkSource>) -> Artwork {
        let source = source.into();
        if self.inner.delivery == ArtworkDelivery::Embedded {
            if !self.inner.warned_deferred.swap(true, Ordering::Relaxed) {
                warn!("deferred artwork has no base64 form: it is not sent");
            }
            return Artwork(Form::Embedded(None));
        }
        let name = self.name_of(&source);
        self.remember(&name, source);
        Artwork::reference(name, self.inner.all_sizes)
    }

    /// The artwork of a media player: the latest source wins. See [`PlayerArtwork`].
    pub fn for_player(&self, player: &EntityHandle<MediaPlayer>) -> PlayerArtwork {
        PlayerArtwork::new(self.clone(), player.clone())
    }

    /// Downloads an image without scaling or caching it, within the limits of a download, from
    /// its URL as it is: no [`SizeRule`] applies. Needs the feature `artwork-download`.
    ///
    /// # Errors
    ///
    /// Why the image could not be downloaded or is not a supported image.
    #[cfg(feature = "artwork-download")]
    pub async fn fetch(&self, request: impl Into<ImageRequest>) -> Result<Image, ArtworkError> {
        let bytes = self.inner.downloader.get(&request.into()).await?;
        Image::from_bytes(bytes)
    }

    /// The sizes a Remote shows artwork in, for a device that scales images itself.
    pub fn preferred_sizes(&self) -> PreferredSizes {
        PreferredSizes::STANDARD
    }

    /// The artwork of a key if it is in the cache: the key of [`ArtworkSource::with_key`], or
    /// for a URL without a key, the URL. Never downloads.
    pub async fn cached(&self, key: &str) -> Option<Artwork> {
        for key in [format!("key:{key}"), format!("url:{key}")] {
            let name = source::name(self.scope.as_deref(), [key.as_str()]);
            let stem = stem(&name, Size::Normal);
            if self.inner.delivery == ArtworkDelivery::Embedded {
                if let Some(image) = self.inner.cache.get(&stem).await {
                    let loaded = Loaded { image, kept: true };
                    return self.artwork(&name, loaded).await.ok();
                }
            } else if self.inner.cache.contains(&stem).await {
                return Some(Artwork::reference(name, self.inner.all_sizes));
            }
        }
        None
    }

    /// The same store for the artwork of one device, or another scope: the same key in two
    /// scopes names two images. It replaces the scope of a scoped store. No I/O.
    pub fn scoped(&self, scope: impl Into<String>) -> ArtworkStore {
        Self {
            inner: self.inner.clone(),
            scope: Some(source::scope_name(&scope.into()).into()),
        }
    }

    /// Removes the images of the scope, or all images if the store has no scope, also those
    /// loaded before a restart and those an entity still reports: remove the entities of a
    /// device first. Loads that run there end without keeping an image, and the sources and
    /// failures there are forgotten.
    ///
    /// # Errors
    ///
    /// [`ArtworkError::Storage`] if a file cannot be removed.
    pub async fn clear(&self) -> Result<(), ArtworkError> {
        let prefix = self.scope.as_deref().map(|scope| format!("{scope}-"));
        let within = |name: &str| prefix.as_deref().is_none_or(|p| name.starts_with(p));
        self.inner.cleared.fetch_add(1, Ordering::SeqCst);
        lock(&self.inner.loads).retain(|name, load| {
            if within(name) {
                load.cancel.cancel();
            }
            !within(name)
        });
        {
            let mut state = lock(&self.inner.state);
            state.sources.retain(|name, _| !within(name));
            state.failures.retain(|name, _| !within(name));
        }
        let removed = self.inner.cache.remove(prefix.as_deref()).await;
        removed.map_err(|error| ArtworkError::Storage(error.to_string()))
    }

    /// Notes that entities report the artwork of the names `used`, and no longer that of
    /// `unused`. No I/O.
    pub(crate) fn track(&self, used: &[String], unused: &[String]) {
        let mut state = lock(&self.inner.state);
        for name in used {
            *state.in_use.entry(name.clone()).or_default() += 1;
        }
        for name in unused {
            if let Some(count) = state.in_use.get_mut(name) {
                *count -= 1;
                if *count == 0 {
                    state.in_use.remove(name);
                }
            }
        }
    }

    /// The image of the artwork `name` in a size, for a request of a Remote.
    pub(crate) async fn serve(&self, name: &str, size: Size) -> Served {
        // The large image has the size of the normal one: the same file, not a copy.
        if size.dimensions() == Size::Normal.dimensions() {
            return self.resolve(name).await;
        }
        let stem = stem(name, size);
        let cleared = self.inner.cleared.load(Ordering::SeqCst);
        if let Some(image) = self.inner.cache.get(&stem).await {
            return Served::Image {
                image,
                cacheable: true,
            };
        }
        match self.resolve(name).await {
            Served::Image { image, cacheable } => match image.fit(size.dimensions()).await {
                Ok(image) => {
                    if cacheable {
                        // On a task of its own: a request that ends leaves no half-kept image.
                        let (inner, image) = (self.inner.clone(), image.clone());
                        let put = tokio::spawn(async move {
                            let protected = inner.protected();
                            inner.cache.put(&stem, &image, &protected).await;
                            if inner.cleared.load(Ordering::SeqCst) != cleared {
                                let _ = inner.cache.remove(Some(&stem)).await;
                            }
                        });
                        let _ = put.await;
                    }
                    Served::Image { image, cacheable }
                }
                Err(_) => Served::Failed,
            },
            other => other,
        }
    }

    /// The normal image of the artwork `name`: from the cache, or loaded from its source.
    async fn resolve(&self, name: &str) -> Served {
        if let Some(image) = self.inner.cache.get(&stem(name, Size::Normal)).await {
            self.release(name);
            return Served::Image {
                image,
                cacheable: true,
            };
        }
        let remembered = {
            let mut state = lock(&self.inner.state);
            state.tick += 1;
            let tick = state.tick;
            state.sources.get_mut(name).map(|remembered| {
                remembered.used = tick;
                (remembered.source.clone(), remembered.scope.clone())
            })
        };
        let Some((source, scope)) = remembered else {
            return Served::NotFound;
        };
        let store = Self {
            inner: self.inner.clone(),
            scope,
        };
        // The first of several sources, which has a name of its own.
        if let [first, _, ..] = source.items.as_slice() {
            let first = source::name(store.scope.as_deref(), [first.key.as_str()]);
            if let Some(image) = self.inner.cache.get(&stem(&first, Size::Normal)).await {
                self.release(name);
                return Served::Image {
                    image,
                    cacheable: true,
                };
            }
        }
        let Ok(_loading) = self.inner.loading.try_acquire() else {
            return Served::Busy;
        };
        let dropped = |origin: &Origin| matches!(origin, Origin::Dropped);
        match store.load_items(&source).await {
            Ok((loaded, index)) => {
                if loaded.kept {
                    self.release(name);
                }
                Served::Image {
                    image: loaded.image,
                    cacheable: index == 0,
                }
            }
            Err(_) if source.items.iter().all(|item| dropped(&item.origin)) => Served::NotFound,
            Err(error) => {
                let source = source.items.iter().map(source::Item::describe);
                let source = source.collect::<Vec<_>>().join(", ");
                warn!(source, %error, "artwork for a Remote cannot be loaded");
                Served::Failed
            }
        }
    }

    /// Drops the bytes of a deferred source: the cache keeps its image now.
    fn release(&self, name: &str) {
        if let Some(remembered) = lock(&self.inner.state).sources.get_mut(name)
            && remembered.source.held() > 0
        {
            remembered.source = remembered.source.without_bytes();
        }
    }

    fn name_of(&self, source: &ArtworkSource) -> String {
        let keys = source.items.iter().map(|item| item.key.as_str());
        source::name(self.scope.as_deref(), keys)
    }

    /// Remembers the source of the artwork `name`. The least recently used ones are forgotten
    /// if there are too many or they hold too many bytes, unless their artwork is in use.
    fn remember(&self, name: &str, source: ArtworkSource) {
        let mut state = lock(&self.inner.state);
        state.tick += 1;
        let remembered = Remembered {
            source,
            scope: self.scope.clone(),
            used: state.tick,
        };
        state.sources.insert(name.to_owned(), remembered);
        let mut held: usize = state.sources.values().map(|r| r.source.held()).sum();
        while state.sources.len() > MAX_SOURCES || held > MAX_HELD {
            let too_many = state.sources.len() > MAX_SOURCES;
            let oldest = state
                .sources
                .iter()
                .filter(|(other, _)| *other != name && !state.in_use.contains_key(*other))
                .filter(|(_, remembered)| too_many || remembered.source.held() > 0)
                .min_by_key(|(_, remembered)| remembered.used)
                .map(|(name, _)| name.clone());
            let Some(forgotten) = oldest.and_then(|oldest| state.sources.remove(&oldest)) else {
                break;
            };
            held -= forgotten.source.held();
        }
    }

    /// Loads the first source that loads, and tells which one it was. Fails with the error of
    /// the last one.
    async fn load_items(&self, source: &ArtworkSource) -> Result<(Loaded, usize), ArtworkError> {
        let mut last = not_cached();
        for (index, item) in source.items.iter().enumerate() {
            match self.load_item(item).await {
                Ok(loaded) => return Ok((loaded, index)),
                Err(error) => last = error,
            }
        }
        Err(last)
    }

    async fn load_item(&self, item: &source::Item) -> Result<Loaded, ArtworkError> {
        let name = source::name(self.scope.as_deref(), [item.key.as_str()]);
        if let Some(image) = self.inner.cache.get(&stem(&name, Size::Normal)).await {
            return Ok(Loaded { image, kept: true });
        }
        if let Some(error) = self.inner.failure(&name, item.variant()) {
            return Err(error);
        }
        let load = {
            let mut loads = lock(&self.inner.loads);
            match loads.get(&name) {
                Some(load) => load.result.clone(),
                None if matches!(item.origin, Origin::Dropped) => return Err(not_cached()),
                None => {
                    let load = Inner::start(&self.inner, name.clone(), item);
                    let result = load.result.clone();
                    loads.insert(name, load);
                    result
                }
            }
        };
        load.await
    }

    /// The artwork of a loaded image, in the form of the delivery.
    async fn artwork(&self, name: &str, loaded: Loaded) -> Result<Artwork, ArtworkError> {
        if self.inner.delivery == ArtworkDelivery::Automatic && loaded.kept {
            return Ok(Artwork::reference(name, self.inner.all_sizes));
        }
        // The driver gets an error, so that it can show an image of its own.
        let uri = loaded.image.to_embedded().await?;
        let uri = uri.ok_or(ArtworkError::TooLarge)?;
        Ok(Artwork(Form::Embedded(Some(uri.into()))))
    }
}

impl Inner {
    /// Starts to load a source on a task of its own.
    fn start(inner: &Arc<Self>, name: String, item: &source::Item) -> Load {
        let (origin, variant) = (item.origin.clone(), item.variant());
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let cancel = inner.stop.child_token();
        let task = {
            let (inner, cancel) = (inner.clone(), cancel.clone());
            tokio::spawn(async move {
                let image = tokio::select! {
                    () = cancel.cancelled() => Err(cleared()),
                    image = inner.fetch_and_fit(origin) => image,
                };
                // Not ended by a `clear`: a file that is being written could not be removed.
                let result = match image {
                    Ok(image) => inner.keep(&name, image, &cancel).await,
                    Err(error) => Err(error),
                };
                {
                    let mut loads = lock(&inner.loads);
                    // Not a later load of the same source.
                    if loads.get(&name).is_some_and(|load| load.id == id) {
                        loads.remove(&name);
                    }
                }
                if let Err(error) = &result
                    && !cancel.is_cancelled()
                    // Nothing is known about the source.
                    && *error != ArtworkError::Busy
                {
                    inner.fail(&name, error.clone(), variant);
                }
                result
            })
        };
        let result = task.map(|joined| {
            joined.unwrap_or_else(|_| Err(ArtworkError::Decode("loading failed".into())))
        });
        Load {
            id,
            result: result.boxed().shared(),
            cancel,
        }
    }

    async fn fetch_and_fit(&self, origin: Origin) -> Result<Image, ArtworkError> {
        let bytes = match origin {
            #[cfg(feature = "artwork-download")]
            Origin::Request(request) => return self.download_and_fit(&request).await,
            Origin::Static(bytes) => Bytes::from_static(bytes),
            Origin::Bytes(bytes) => bytes,
            Origin::Dropped => return Err(not_cached()),
        };
        fit(bytes).await
    }

    /// Downloads the image at the size the library needs if a size rule knows how, else, or if
    /// that fails, at its URL.
    #[cfg(feature = "artwork-download")]
    async fn download_and_fit(&self, request: &ImageRequest) -> Result<Image, ArtworkError> {
        if let Some(url) = self
            .size_rules
            .rewrite(request.url(), Size::Normal.dimensions())
        {
            let original = redacted(request.url());
            debug!(url = %original, sized = %redacted(url.as_str()), "requesting the image at its size");
            let sized = match self.downloader.get(&request.at(&url)).await {
                Ok(bytes) => fit(bytes).await,
                Err(error) => Err(error),
            };
            match sized {
                Ok(image) => return Ok(image),
                Err(error) if !falls_back(&error) => return Err(error),
                Err(error) => {
                    debug!(url = %original, %error, "the image at its size failed: loading the original");
                }
            }
        }
        fit(self.downloader.get(request).await?).await
    }

    /// Writes a loaded image to the cache, unless its load was cancelled.
    async fn keep(
        &self,
        name: &str,
        image: Image,
        cancel: &CancellationToken,
    ) -> Result<Loaded, ArtworkError> {
        if cancel.is_cancelled() {
            return Err(cleared());
        }
        let stem = stem(name, Size::Normal);
        let kept = self.cache.put(&stem, &image, &self.protected()).await;
        if cancel.is_cancelled() {
            // Cleared while it was written.
            let _ = self.cache.remove(Some(&stem)).await;
            return Err(cleared());
        }
        Ok(Loaded { image, kept })
    }

    /// The error of a source that failed less than a minute ago, unless it was requested in
    /// another way then, such as with another token.
    fn failure(&self, name: &str, variant: u64) -> Option<ArtworkError> {
        let mut state = lock(&self.state);
        let failure = state.failures.get(name)?;
        if failure.at.elapsed() < FAILURE_TIME && failure.variant == variant {
            return Some(failure.error.clone());
        }
        state.failures.remove(name);
        None
    }

    fn fail(&self, name: &str, error: ArtworkError, variant: u64) {
        let mut state = lock(&self.state);
        if state.failures.len() >= MAX_FAILURES {
            let oldest = state.failures.iter().min_by_key(|(_, failure)| failure.at);
            if let Some(oldest) = oldest.map(|(name, _)| name.clone()) {
                state.failures.remove(&oldest);
            }
        }
        let at = Instant::now();
        let failure = Failure { error, at, variant };
        state.failures.insert(name.to_owned(), failure);
    }

    /// Whether the image of artwork is at hand: in the cache, or in the artwork itself.
    async fn holds(&self, artwork: &Artwork) -> bool {
        match &artwork.0 {
            Form::Reference { name, .. } => self.cache.contains(&stem(name, Size::Normal)).await,
            Form::Embedded(_) => true,
        }
    }

    /// The names of the images that must not be removed to make room: those of artwork in
    /// use, and those of their sources.
    fn protected(&self) -> HashSet<String> {
        let state = lock(&self.state);
        let mut names: HashSet<String> = state.in_use.keys().cloned().collect();
        for name in state.in_use.keys() {
            if let Some(remembered) = state.sources.get(name) {
                let scope = remembered.scope.as_deref();
                let items = remembered.source.items.iter();
                names.extend(items.map(|item| source::name(scope, [item.key.as_str()])));
            }
        }
        names
    }
}

/// A small PNG image, for the tests of other modules.
#[cfg(test)]
pub(crate) fn image_for_tests() -> Bytes {
    image::tests::png(8, 8)
}

/// The file stem of an image in a size.
fn stem(name: &str, size: Size) -> String {
    format!("{name}-{}", size.as_str())
}

impl std::fmt::Debug for ArtworkStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ArtworkStore")
            .field("delivery", &self.inner.delivery)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::cache::tests::TestDir;
    use super::image::tests::{jpeg, noise, png};
    use super::*;

    fn settings(dir: Option<&TestDir>, delivery: ArtworkDelivery, limit: u64) -> Settings {
        Settings {
            delivery,
            all_sizes: false,
            dir: dir.map(|dir| dir.0.clone()),
            limit,
            #[cfg(feature = "artwork-download")]
            size_rules: size::SizeRules::default(),
        }
    }

    fn store(dir: &TestDir) -> ArtworkStore {
        let settings = settings(Some(dir), ArtworkDelivery::Automatic, 100_000_000);
        ArtworkStore::new(settings, CancellationToken::new())
    }

    fn name(artwork: &Artwork) -> &str {
        match &artwork.0 {
            Form::Reference { name, .. } => name,
            Form::Embedded(_) => panic!("not a reference: {artwork:?}"),
        }
    }

    /// The image a Remote gets for the artwork, and whether it may keep it.
    async fn served(store: &ArtworkStore, artwork: &Artwork, size: Size) -> Option<(Image, bool)> {
        match store.serve(name(artwork), size).await {
            Served::Image { image, cacheable } => Some((image, cacheable)),
            Served::NotFound => None,
            Served::Failed | Served::Busy => panic!("failed"),
        }
    }

    fn embedded(artwork: &Artwork) -> Option<&str> {
        match &artwork.0 {
            Form::Embedded(uri) => uri.as_deref(),
            Form::Reference { .. } => panic!("not base64: {artwork:?}"),
        }
    }

    #[tokio::test]
    async fn bytes_are_loaded_scaled_and_served() {
        let dir = TestDir::new();
        let store = store(&dir);
        let bytes = jpeg(1500, 1000);
        let artwork = store.load(bytes.clone()).await.unwrap();
        assert_eq!(store.load(bytes).await.unwrap(), artwork);
        let (image, cacheable) = served(&store, &artwork, Size::Normal).await.unwrap();
        assert_eq!(image.size(), ImageSize::new(480, 320));
        assert!(cacheable);
        // Another size is made from the normal one at the first request, and kept.
        let (small, _) = served(&store, &artwork, Size::Small).await.unwrap();
        assert_eq!(small.size(), ImageSize::new(60, 40));
        assert!(dir.0.join(format!("{}-small.jpg", name(&artwork))).exists());
        // The large one has the size of the normal one: it is that image, not a second file.
        let (large, _) = served(&store, &artwork, Size::Large).await.unwrap();
        assert_eq!(large, image);
        assert!(!dir.0.join(format!("{}-large.jpg", name(&artwork))).exists());

        // Not an image: the error says so, and nothing is kept.
        let error = store.load(b"<html></html>".to_vec()).await;
        assert_eq!(error, Err(ArtworkError::UnsupportedFormat));
        assert_eq!(store.preferred_sizes(), PreferredSizes::STANDARD);
        assert_eq!(store.preferred_sizes().normal, ImageSize::new(480, 480));
    }

    #[tokio::test]
    async fn a_key_names_the_image_and_finds_it_again() {
        let dir = TestDir::new();
        let store = store(&dir);
        assert_eq!(store.cached("track-1").await, None);
        let one = store
            .load(ArtworkSource::from(jpeg(10, 10)).with_key("track-1"))
            .await;
        let one = one.unwrap();
        let two = store
            .load(ArtworkSource::from(jpeg(20, 20)).with_key("track-2"))
            .await;
        assert_ne!(one, two.unwrap());
        assert_eq!(store.cached("track-1").await, Some(one.clone()));
        assert_eq!(store.cached("track-3").await, None);

        // Also after a restart.
        assert_eq!(super::tests::store(&dir).cached("track-1").await, Some(one));
    }

    #[tokio::test]
    async fn the_same_key_in_two_scopes() {
        let dir = TestDir::new();
        let store = store(&dir);
        let (one, two) = (store.scoped("device-1"), store.scoped("device-2"));
        let first = one
            .load(ArtworkSource::from(jpeg(10, 10)).with_key("track-1"))
            .await;
        let second = two
            .load(ArtworkSource::from(jpeg(20, 20)).with_key("track-1"))
            .await;
        let (first, second) = (first.unwrap(), second.unwrap());
        assert_ne!(first, second);
        assert_eq!(one.cached("track-1").await, Some(first.clone()));
        assert_eq!(store.cached("track-1").await, None);
        // A scope replaces the one before.
        assert_eq!(
            two.scoped("device-1").cached("track-1").await,
            Some(first.clone())
        );

        // After a restart, the images of one scope are removed.
        let restarted = super::tests::store(&dir);
        restarted.scoped("device-1").clear().await.unwrap();
        assert_eq!(restarted.scoped("device-1").cached("track-1").await, None);
        let (image, _) = served(&restarted, &second, Size::Normal).await.unwrap();
        assert_eq!(image.size(), ImageSize::new(20, 20));
        assert!(served(&restarted, &first, Size::Normal).await.is_none());
        restarted.clear().await.unwrap();
        assert!(served(&restarted, &second, Size::Normal).await.is_none());
    }

    #[tokio::test]
    async fn base64_when_chosen() {
        let dir = TestDir::new();
        let settings = settings(Some(&dir), ArtworkDelivery::Embedded, 100_000_000);
        let store = ArtworkStore::new(settings, CancellationToken::new());
        // A PNG image stays one, with its transparency.
        let artwork = store.load(png(30, 30)).await.unwrap();
        assert!(
            embedded(&artwork)
                .unwrap()
                .starts_with("data:image/png;base64,")
        );
        let cached = store
            .load(ArtworkSource::from(jpeg(10, 10)).with_key("k"))
            .await;
        assert_eq!(store.cached("k").await, Some(cached.unwrap()));

        // Deferred artwork has no base64 form.
        assert_eq!(embedded(&store.defer(jpeg(10, 10))), None);

        // An image whose base64 is over 128 KiB cannot be loaded: the driver can show its own.
        assert_eq!(
            store.load(noise(480, 480)).await,
            Err(ArtworkError::TooLarge)
        );
    }

    #[tokio::test]
    async fn an_image_that_does_not_fit_is_sent_as_base64() {
        let dir = TestDir::new();
        let len = jpeg(40, 40).len() as u64;
        let settings = settings(Some(&dir), ArtworkDelivery::Automatic, len * 5 / 2);
        let store = ArtworkStore::new(settings, CancellationToken::new());
        let a = store.load(jpeg(40, 40)).await.unwrap();
        let b = store
            .load(ArtworkSource::from(jpeg(40, 40)).with_key("b"))
            .await;
        let b = b.unwrap();
        store.track(&[name(&a).to_owned(), name(&b).to_owned()], &[]);

        // Only images in use are left.
        let c = store
            .load(ArtworkSource::from(jpeg(40, 40)).with_key("c"))
            .await;
        assert!(
            embedded(&c.unwrap())
                .unwrap()
                .starts_with("data:image/jpeg;base64,")
        );

        // The disk is full at both tries.
        store.track(&[], &[name(&b).to_owned()]);
        *store.inner.cache.failing_writes.lock().unwrap() = 2;
        let d = store
            .load(ArtworkSource::from(jpeg(40, 40)).with_key("d"))
            .await;
        assert!(embedded(&d.unwrap()).is_some());
        // At the first try only: room is made, and it is kept.
        *store.inner.cache.failing_writes.lock().unwrap() = 1;
        let e = store
            .load(ArtworkSource::from(jpeg(40, 40)).with_key("e"))
            .await;
        assert!(matches!(e.unwrap().0, Form::Reference { .. }));

        // The memory cache, full of images in use.
        let memory = ArtworkStore::detached();
        let image = noise(200, 200);
        let count = cache::MEMORY_LIMIT / image.len() as u64;
        let mut names = Vec::new();
        for n in 0..count {
            let source = ArtworkSource::from(image.clone()).with_key(n.to_string());
            names.push(name(&memory.load(source).await.unwrap()).to_owned());
        }
        memory.track(&names, &[]);
        let other = memory
            .load(ArtworkSource::from(image).with_key("other"))
            .await;
        assert!(embedded(&other.unwrap()).is_some());
    }

    #[tokio::test]
    async fn deferred_artwork_is_loaded_when_a_remote_asks() {
        let store = ArtworkStore::detached();
        let artwork = store.defer(jpeg(600, 600));
        // Loaded by the request.
        let (image, cacheable) = served(&store, &artwork, Size::Normal).await.unwrap();
        assert_eq!((image.size(), cacheable), (ImageSize::new(480, 480), true));
        assert_eq!(store.defer(jpeg(600, 600)), artwork);
        // An unknown name.
        assert!(matches!(
            store.serve("0123", Size::Normal).await,
            Served::NotFound
        ));
    }

    #[tokio::test]
    async fn sources_in_use_are_remembered_beyond_the_limit() {
        let store = ArtworkStore::detached();
        let first = store.defer(ArtworkSource::from(jpeg(10, 10)).with_key("first"));
        let kept = store.defer(ArtworkSource::from(jpeg(10, 10)).with_key("kept"));
        store.track(&[name(&kept).to_owned()], &[]);
        for n in 0..MAX_SOURCES {
            store.defer(ArtworkSource::from(Bytes::new()).with_key(n.to_string()));
        }
        assert!(served(&store, &first, Size::Normal).await.is_none());
        assert!(served(&store, &kept, Size::Normal).await.is_some());
    }

    #[tokio::test]
    async fn deferred_bytes_are_not_kept_for_long() {
        let store = ArtworkStore::detached();
        let held = || -> usize {
            let state = lock(&store.inner.state);
            state.sources.values().map(|r| r.source.held()).sum()
        };
        // Deferred again when the image is in the cache: dropped at the next request.
        store.load(jpeg(50, 50)).await.unwrap();
        let artwork = store.defer(jpeg(50, 50));
        assert_eq!(held(), jpeg(50, 50).len());
        assert!(served(&store, &artwork, Size::Normal).await.is_some());
        assert_eq!(held(), 0);

        // Never requested: at most 16 MiB, the latest ones.
        let mib = Bytes::from(vec![0; 1024 * 1024]);
        for n in 0..20 {
            store.defer(ArtworkSource::from(mib.clone()).with_key(n.to_string()));
        }
        assert_eq!(held(), MAX_HELD);
        let key = |n: u32| source::name(None, [format!("key:{n}").as_str()]);
        let state = lock(&store.inner.state);
        assert!(!state.sources.contains_key(&key(3)) && state.sources.contains_key(&key(4)));
    }

    #[tokio::test]
    async fn images_in_the_cache_are_served_while_others_load() {
        let store = ArtworkStore::detached();
        let cached = store.load(jpeg(10, 10)).await.unwrap();
        let fallback = store.defer(ArtworkSource::from(jpeg(10, 10)).or(png(1, 1)));
        let deferred = store.defer(jpeg(20, 20));
        let _loading = store.inner.loading.acquire_many(MAX_LOADING as u32).await;
        assert!(served(&store, &cached, Size::Normal).await.is_some());
        assert!(served(&store, &fallback, Size::Normal).await.is_some());
        let busy = store.serve(name(&deferred), Size::Normal).await;
        assert!(matches!(busy, Served::Busy));
    }

    #[tokio::test]
    async fn clear_removes_images_that_are_being_written() {
        // At any moment of the load.
        for steps in 0..60 {
            let dir = TestDir::new();
            let store = store(&dir);
            let device = store.scoped("device-1");
            let load = tokio::spawn({
                let device = device.clone();
                async move { device.load(jpeg(40, 40)).await }
            });
            // A load that starts after the `clear` keeps its image.
            while lock(&store.inner.loads).is_empty() && !load.is_finished() {
                tokio::task::yield_now().await;
            }
            for _ in 0..steps {
                tokio::time::sleep(Duration::from_micros(50)).await;
            }
            device.clear().await.unwrap();
            let _ = load.await.unwrap();
            // What a blocking thread may still do.
            tokio::time::sleep(Duration::from_millis(2)).await;
            let left = std::fs::read_dir(&dir.0).unwrap().count();
            assert_eq!(left, 0, "after {steps} steps");
        }
    }

    #[tokio::test]
    async fn the_first_source_that_loads_is_used() {
        let store = ArtworkStore::detached();
        // As `include_bytes!` gives it.
        let icon: &'static [u8] = Box::leak(png(8, 8).to_vec().into_boxed_slice());
        let source = ArtworkSource::from(b"broken".to_vec()).or(icon);
        let artwork = store.load(source.clone()).await.unwrap();
        let (image, cacheable) = served(&store, &artwork, Size::Normal).await.unwrap();
        assert_eq!(image.bytes().as_ref(), icon);
        // A fallback is not kept by the Remote.
        assert!(!cacheable);

        // None loads: the error of the last one.
        let none = ArtworkSource::from(png(1, 1).slice(..20)).or(b"broken".to_vec());
        assert_eq!(store.load(none).await, Err(ArtworkError::UnsupportedFormat));
    }

    #[test]
    fn artwork_in_use_is_counted_per_entity() {
        let store = ArtworkStore::detached();
        let a = || vec!["a".to_owned()];
        store.track(&a(), &[]);
        store.track(&a(), &[]);
        store.track(&[], &a());
        assert!(store.inner.protected().contains("a"));
        store.track(&[], &a());
        assert!(!store.inner.protected().contains("a"));

        // The images of the sources of artwork in use are kept as well.
        let source = ArtworkSource::from(vec![1]).or(vec![2]);
        let items: Vec<String> = source.items.iter().map(|item| item.key.clone()).collect();
        let artwork = store.scoped("device").defer(source);
        store.track(&[name(&artwork).to_owned()], &[]);
        let scope = source::scope_name("device");
        let protected = store.inner.protected();
        for key in &items {
            assert!(protected.contains(&source::name(Some(&scope), [key.as_str()])));
        }
    }

    #[test]
    fn the_environment_ranks_above_the_code() {
        let resolve = |config: ArtworkConfig, size, base: Option<&str>| {
            config.resolve(size, base.map(str::to_owned))
        };
        let (settings, base) = resolve(ArtworkConfig::new(), None, None).unwrap();
        assert_eq!((settings.limit, base), (100_000_000, None));
        assert_eq!(
            settings.dir,
            Some(crate::config::data_dir().join("artwork"))
        );

        let code = || {
            ArtworkConfig::new()
                .cache_size_mb(200)
                .cache_dir("/tmp/covers")
                .base_url("https://nas.example:8443/driver/")
                .delivery(ArtworkDelivery::Embedded)
                .all_sizes(true)
        };
        let (settings, base) = resolve(code(), None, None).unwrap();
        assert_eq!(settings.limit, 200_000_000);
        assert_eq!(settings.dir, Some(PathBuf::from("/tmp/covers")));
        assert_eq!(base.as_deref(), Some("https://nas.example:8443/driver"));
        assert!(settings.all_sizes && settings.delivery == ArtworkDelivery::Embedded);

        let (settings, base) = resolve(code(), Some(20), Some("http://192.0.2.10:8080")).unwrap();
        assert_eq!(settings.limit, 20_000_000);
        assert_eq!(base.as_deref(), Some("http://192.0.2.10:8080"));
        assert_eq!(resolve(code(), Some(0), None).unwrap().0.limit, 0);

        // A base the code sets that cannot be used.
        let invalid = ArtworkConfig::new().base_url("nas.example");
        let error = resolve(invalid, None, None).unwrap_err();
        assert!(matches!(&error, Error::InvalidSetting(text) if text.contains("artwork base URL")));
    }

    #[cfg(feature = "artwork-download")]
    mod download {
        use super::super::download::tests::{Reply, Server, provider};
        use super::*;

        #[tokio::test]
        async fn a_url_is_downloaded_once() {
            provider();
            let server = Server::start(|_| Reply::Image(jpeg(100, 100))).await;
            let url = format!("{}/cover.jpg", server.url);
            let dir = TestDir::new();
            let store = store(&dir);
            let loads = (0..3).map(|_| store.load(url.as_str()));
            let artworks = futures_util::future::join_all(loads).await;
            assert!(artworks.iter().all(|artwork| artwork == &artworks[0]));
            assert_eq!(server.paths().len(), 1);
            assert_eq!(store.cached(&url).await, Some(artworks[0].clone().unwrap()));

            // After a restart: from the cache.
            let restarted = super::store(&dir);
            assert_eq!(restarted.load(url.as_str()).await, artworks[0]);
            assert_eq!(server.paths().len(), 1);

            // A key for an image that changes behind the URL.
            let one = store
                .load(ArtworkSource::from(url.as_str()).with_key("track-1"))
                .await;
            let two = store
                .load(ArtworkSource::from(url.as_str()).with_key("track-2"))
                .await;
            assert_ne!(one.unwrap(), two.unwrap());
            assert_eq!(server.paths().len(), 3);
        }

        #[tokio::test]
        async fn a_failed_source_is_not_requested_again_for_a_minute() {
            provider();
            let server = Server::start(|_| Reply::Status(404)).await;
            let url = format!("{}/missing.jpg", server.url);
            let store = ArtworkStore::detached();
            assert_eq!(
                store.load(url.as_str()).await,
                Err(ArtworkError::Status(404))
            );

            tokio::time::pause();
            tokio::time::advance(Duration::from_secs(10)).await;
            assert_eq!(
                store.load(url.as_str()).await,
                Err(ArtworkError::Status(404))
            );
            assert_eq!(server.paths().len(), 1);
            tokio::time::advance(Duration::from_secs(51)).await;
            tokio::time::resume();
            assert_eq!(
                store.load(url.as_str()).await,
                Err(ArtworkError::Status(404))
            );
            assert_eq!(server.paths().len(), 2);
        }

        #[tokio::test]
        async fn a_failure_does_not_apply_to_a_request_with_another_token() {
            provider();
            let server = Server::start(|_| Reply::Status(401)).await;
            let request = |token: &str| {
                ImageRequest::new(format!("{}/cover.jpg", server.url)).header("X-Token", token)
            };
            let store = ArtworkStore::detached();
            for (token, requests) in [("old", 1), ("old", 1), ("new", 2)] {
                let error = store.load(request(token)).await;
                assert_eq!(error, Err(ArtworkError::Status(401)));
                assert_eq!(server.paths().len(), requests, "{token}");
            }
        }

        #[tokio::test]
        async fn a_missing_cover_falls_back_to_a_bundled_icon() {
            provider();
            let server = Server::start(|_| Reply::Status(404)).await;
            let url = format!("{}/missing.jpg", server.url);
            let store = ArtworkStore::detached();
            let source = ArtworkSource::from(url.as_str()).or(png(8, 8));
            let artwork = store.load(source).await.unwrap();
            let (image, cacheable) = served(&store, &artwork, Size::Normal).await.unwrap();
            assert_eq!((image.bytes(), cacheable), (&png(8, 8), false));
        }

        #[tokio::test]
        async fn deferred_urls_are_downloaded_when_requested() {
            provider();
            let server = Server::start(|_| Reply::Image(jpeg(10, 10))).await;
            let store = ArtworkStore::detached();
            let covers: Vec<Artwork> = (0..50)
                .map(|n| store.defer(format!("{}/{n}.jpg", server.url)))
                .collect();
            assert!(server.paths().is_empty());
            assert!(served(&store, &covers[7], Size::Normal).await.is_some());
            assert_eq!(server.paths(), ["/7.jpg"]);
        }

        #[tokio::test]
        async fn clear_ends_a_load_without_keeping_its_image() {
            provider();
            let server = Server::start(|_| Reply::Silent).await;
            let url = format!("{}/slow.jpg", server.url);
            let store = ArtworkStore::detached().scoped("device-1");
            let load = tokio::spawn({
                let store = store.clone();
                async move { store.load(url.as_str()).await }
            });
            while server.paths().is_empty() {
                tokio::task::yield_now().await;
            }
            store.clear().await.unwrap();
            assert_eq!(load.await.unwrap(), Err(ArtworkError::Cleared));
        }

        #[tokio::test]
        async fn loads_end_when_the_driver_stops() {
            provider();
            let server = Server::start(|_| Reply::Silent).await;
            let url = format!("{}/slow.jpg", server.url);
            let stop = CancellationToken::new();
            let settings = settings(None, ArtworkDelivery::Automatic, 0);
            let store = ArtworkStore::new(settings, stop.clone());
            let load = tokio::spawn(async move { store.load(url.as_str()).await });
            while server.paths().is_empty() {
                tokio::task::yield_now().await;
            }
            stop.cancel();
            assert_eq!(load.await.unwrap(), Err(ArtworkError::Cleared));
        }

        #[tokio::test]
        async fn a_downloaded_image_on_its_own() {
            provider();
            let server = Server::start(|_| Reply::Image(png(300, 200))).await;
            let store = ArtworkStore::detached();
            let image = store
                .fetch(ImageRequest::new(format!("{}/a.png", server.url)))
                .await;
            let image = image.unwrap();
            assert_eq!(image.format(), ImageFormat::Png);
            let icon = image.fit(ImageSize::new(100, 100)).await.unwrap();
            assert_eq!(icon.size(), ImageSize::new(100, 67));
            assert!(icon.to_data_uri().starts_with("data:image/png;base64,"));
        }
    }

    /// Size rules: the image is requested at its size, the original is the fallback.
    #[cfg(feature = "artwork-download")]
    mod sized {
        use std::sync::Arc;

        use super::super::download::tests::{Received, Reply, Server, provider};
        use super::super::size::{SizeRule, SizeRules, Url};
        use super::*;

        const TRANSCODE: &str = "/photo/:/transcode?width=1000&height=1000&url=%2Fa";
        const SIZED: &str = "/photo/:/transcode?width=480&height=480&url=%2Fa";

        fn store_with(dir: &TestDir, size_rules: SizeRules) -> ArtworkStore {
            let mut settings = settings(Some(dir), ArtworkDelivery::Automatic, 100_000_000);
            settings.size_rules = size_rules;
            ArtworkStore::new(settings, CancellationToken::new())
        }

        #[tokio::test]
        async fn the_image_is_requested_at_its_size_and_named_by_its_url() {
            provider();
            let server = Server::start(|_| Reply::Image(jpeg(480, 480))).await;
            let url = format!("{}{TRANSCODE}", server.url);
            let dir = TestDir::new();
            let store = store(&dir);
            let artwork = store.load(url.as_str()).await.unwrap();
            assert_eq!(server.paths(), [SIZED]);
            assert_eq!(store.cached(&url).await, Some(artwork));
        }

        #[tokio::test]
        async fn the_original_is_the_fallback() {
            provider();
            let server = Server::start(|path| match path {
                SIZED => Reply::Status(404),
                _ => Reply::Image(jpeg(100, 100)),
            })
            .await;
            let url = format!("{}{TRANSCODE}", server.url);
            let dir = TestDir::new();
            let store = store(&dir);
            let artwork = store.load(url.as_str()).await.unwrap();
            assert_eq!(server.paths(), [SIZED, TRANSCODE]);
            assert_eq!(store.cached(&url).await, Some(artwork));
        }

        #[tokio::test(start_paused = true)]
        async fn a_server_that_does_not_answer_is_not_asked_again() {
            provider();
            let server = Server::start(|_| Reply::Silent).await;
            let url = format!("{}{TRANSCODE}", server.url);
            let store = ArtworkStore::detached();
            assert_eq!(store.load(url.as_str()).await, Err(ArtworkError::Timeout));
        }

        #[test]
        fn the_original_is_loaded_unless_the_server_did_not_answer() {
            for error in [ArtworkError::Timeout, ArtworkError::Busy] {
                assert!(!falls_back(&error), "{error}");
            }
            for error in [
                ArtworkError::Status(404),
                ArtworkError::TooLarge,
                ArtworkError::InvalidUrl,
                ArtworkError::Download("refused".into()),
                ArtworkError::Decode("not an image".into()),
            ] {
                assert!(falls_back(&error), "{error}");
            }
        }

        #[tokio::test]
        async fn headers_go_only_to_the_origin_of_the_url() {
            provider();
            let other = Server::start(|_| Reply::Image(jpeg(10, 10))).await;
            let server = Server::start(|_| Reply::Image(jpeg(10, 10))).await;
            let elsewhere = Url::parse(&format!("{}/small.jpg", other.url)).unwrap();
            let same = Url::parse(&format!("{}/small.jpg", server.url)).unwrap();
            let token = |received: &Received| {
                let mut headers = received.headers.iter();
                headers.any(|(name, value)| name == "x-token" && value == "secret")
            };
            for (to, with_token) in [(elsewhere, false), (same, true)] {
                let target = to.clone();
                let rule = move |_: &Url, _: ImageSize| Some(target.clone());
                let rules = SizeRules {
                    driver: vec![Arc::new(rule) as Arc<dyn SizeRule>],
                    builtin: true,
                };
                let dir = TestDir::new();
                let request = ImageRequest::new(format!("{}/cover.jpg", server.url))
                    .header("X-Token", "secret");
                store_with(&dir, rules).load(request).await.unwrap();
                let received = if with_token { &server } else { &other };
                let last = received.received.lock().unwrap().last().cloned().unwrap();
                assert_eq!(last.path, "/small.jpg");
                assert_eq!(token(&last), with_token, "{to}");
            }
            assert!(!server.paths().contains(&"/cover.jpg".to_owned()));
        }

        #[tokio::test]
        async fn the_built_in_rules_can_be_turned_off() {
            provider();
            let server = Server::start(|_| Reply::Image(jpeg(10, 10))).await;
            let dir = TestDir::new();
            let rules = SizeRules {
                driver: Vec::new(),
                builtin: false,
            };
            let store = store_with(&dir, rules);
            store
                .load(format!("{}{TRANSCODE}", server.url))
                .await
                .unwrap();
            assert_eq!(server.paths(), [TRANSCODE]);
        }
    }
}
