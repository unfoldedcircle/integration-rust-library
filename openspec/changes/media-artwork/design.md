# Design

## Context

### Current State Analysis (commit `d8b3ed0`)

- **Artwork is a plain string.** `MediaPlayerUpdate` is a map of attributes
  (`crates/ucr-integration/src/entity/media_player.rs:365`) with four setters, `image_url` and its three
  sizes (`:549`-`:567`), that store what they get. `MediaItem::thumbnail` does the same (`media.rs:321`);
  a thumbnail over 32768 characters is left out (`media.rs:33`, `:530`). There is no image code, HTTP
  client or HTTP server in the library.
- **Each Remote gets its own message.** `entity_change` is built inside the loop over the sessions
  (`engine/core.rs:1323`-`:1348`). The other places that send attributes are the new subscription
  (`:1495`), `entity_states` (`:1532`) and the end of standby (`:1729`). Browse and search answers pass
  `Input::MediaFinished` (`:736`). These five places are all a per-Remote value has to reach.
- **The transport hands every connection to the WebSocket handshake** (`transport.rs:370`), plain or TLS
  (`:176`). A plain HTTP request fails it. A connection takes one of 10 slots when it is accepted
  (`:126`, default in `integration.rs:105`), before its request is known.
- **The directory exists, the limit does not.** `config::data_dir()` is `UC_DATA_HOME`, else the
  configuration directory. `UC_SETUP_TIMEOUT` is the precedent for a variable that overrides the code.
- **TLS without a provider** is settled in ADR 0007. `tests/tls.rs` installs its own.

### What drivers need

Survey of six drivers, the Node.js and Python libraries and the Remote UI (`remote-ui`, commit
`ba36089`), by reading their source:

| Need | Seen in |
| --- | --- |
| Pass a URL through | all drivers that have one; must stay the default |
| Complete a server-relative path | a driver for a home automation server |
| Serve bytes the device pushes | a streaming box driver, with its own listener on a second port |
| Download, scale, cache app icons | a TV driver, which re-encodes the icon on every use |
| Same URL, other image | a receiver driver, which adds a hash to the URL |
| Protection against late results, clearing of old images | written by one driver; open or past bugs in three |

What the Remote UI does, and what follows from it:

| Behaviour of the UI | Consequence |
| --- | --- |
| It ignores an unchanged `media_image_url` | another image needs another URL; the same image must keep it |
| It ends a download after 15 s and gives up after 3 attempts | the driver has to answer in less, so loading ends after 10 s |
| It ignores TLS errors for `media_image_url`, but no such code was found for thumbnails | a self-signed certificate alone is no reason to download; thumbnails may need it |
| It decodes percent-encoding in thumbnail URLs | URLs of the library have only letters, digits, `/` and `-` in the path |
| It logs the URL of a failed download | a source with a token is better loaded by the driver |
| It does not read the small, medium and large image | all sizes stay off by default |

The formats, read from the source of both Remote UIs and their builds on 2026-12-16, not tested:

| | JPEG, PNG | GIF | WebP |
| --- | --- | --- | --- |
| Integration API | documented | not documented | not documented |
| Qt UI on the Remote | yes | yes, part of Qt | very likely: the build includes the Qt module for it |
| Qt UI, desktop builds | yes | yes | no: the build leaves the module out |
| Flutter UI | yes | yes | yes |

So the library keeps converting WebP and GIF. It costs little, works with every UI, and an animation
would only show its first image or cost energy.

The Integration API documents 420 x 420 as the size of the large image and 480 x 480 for thumbnails. The
library uses 480 x 480 for both, as the maintainers asked.

The Remote asks drivers to use less than 100 MB of memory, which sets the limits below.

## Goals / Non-Goals

**Goals:**

- One call for the common case; nothing changes for a driver that does not make it.
- The driver never knows its own address, the form of delivery or a pixel size.
- The form of delivery can change later inside the library.
- The decision about a URL is made per Remote.

**Non-Goals:**

- Implementing `intg://`. Its format and how a driver learns that the Remote supports it are not
  defined yet. The design only makes sure it fits.
- Changing or downloading a URL the driver set with `image_url` or `thumbnail`.
- Service-specific URLs, SVG, AVIF, animation, a placeholder image.
- Artwork in other places, such as page backgrounds. The image of a setup page can use
  `Image::to_base64`.

## The public API

Additive, no breaking change. Module `ucr_integration::artwork`, feature `artwork`; items marked (D)
need `artwork-download`.

```rust
impl IntegrationHandle {
    pub fn artwork(&self) -> ArtworkStore;
}
impl IntegrationBuilder {
    /// Optional: without it the defaults apply.
    pub fn artwork(self, config: ArtworkConfig) -> Self;
}

pub struct ArtworkConfig { /* private */ }
impl ArtworkConfig {
    pub fn new() -> Self;
    pub fn delivery(self, delivery: ArtworkDelivery) -> Self;
    /// For example behind a reverse proxy. Checked by `bind`.
    pub fn base_url(self, url: impl Into<String>) -> Self;
    pub fn all_sizes(self, all: bool) -> Self;
    pub fn cache_dir(self, dir: impl Into<PathBuf>) -> Self;
    pub fn cache_size_mb(self, megabytes: u32) -> Self;
}

#[non_exhaustive]
pub enum ArtworkDelivery {
    /// The library chooses: today always a URL on the WebSocket port. Default.
    Automatic,
    /// A base64 data URI in the message.
    Embedded,
}

#[derive(Clone)]
pub struct ArtworkStore { /* shared */ }
impl ArtworkStore {
    pub async fn load(&self, source: impl Into<ArtworkSource>) -> Result<Artwork, ArtworkError>;
    pub fn defer(&self, source: impl Into<ArtworkSource>) -> Artwork;
    pub fn for_player(&self, player: &EntityHandle<MediaPlayer>) -> PlayerArtwork;
    pub async fn fetch(&self, request: impl Into<ImageRequest>) -> Result<Image, ArtworkError>; // (D)
    pub fn preferred_sizes(&self) -> PreferredSizes;
    /// The artwork of a key (for a URL without a key, the URL) if it is cached. Never downloads.
    pub async fn cached(&self, key: &str) -> Option<Artwork>;
    /// The same store for the artwork of one device. Replaces the scope of a scoped store.
    pub fn scoped(&self, scope: impl Into<String>) -> ArtworkStore;
    /// Removes the images of the scope, or all images if the store has none.
    pub async fn clear(&self) -> Result<(), ArtworkError>;
}

/// Where an image comes from.
#[derive(Clone)]
pub struct ArtworkSource { /* private */ }
impl ArtworkSource {
    pub fn with_key(self, key: impl Into<String>) -> Self;
    pub fn or(self, other: impl Into<ArtworkSource>) -> Self;
}
impl From<Image> for ArtworkSource {}
impl From<Bytes> for ArtworkSource {}
impl From<Vec<u8>> for ArtworkSource {}
impl From<&'static [u8]> for ArtworkSource {}
impl From<&str> for ArtworkSource {}         // (D) a URL
impl From<String> for ArtworkSource {}       // (D) a URL
impl From<ImageRequest> for ArtworkSource {} // (D)

#[derive(Clone)]
pub struct ImageRequest { /* private */ } // (D)
impl ImageRequest {
    pub fn new(url: impl Into<String>) -> Self;
    pub fn header(self, name: impl Into<String>, value: impl Into<String>) -> Self;
    pub fn accept_invalid_certs(self, accept: bool) -> Self;
}

/// Artwork to report. It has no URL to read: each Remote gets its own.
#[derive(Clone, PartialEq, Eq)]
pub struct Artwork { /* private */ }

/// The artwork of one media player: the latest source wins. Dropping it ends the loading.
pub struct PlayerArtwork { /* private */ }
impl PlayerArtwork {
    pub fn show(&self, source: impl Into<ArtworkSource>);
    pub fn clear(&self);
}

#[derive(Clone)]
pub struct Image { /* private */ }
impl Image {
    pub fn from_bytes(bytes: impl Into<Bytes>) -> Result<Self, ArtworkError>;
    pub fn format(&self) -> ImageFormat;
    pub fn size(&self) -> ImageSize;
    pub fn bytes(&self) -> &Bytes;
    pub async fn fit(&self, size: ImageSize) -> Result<Self, ArtworkError>;
    pub fn to_base64(&self) -> String;
    pub fn to_data_uri(&self) -> String;
}

pub struct ImageSize { pub width: u32, pub height: u32 }
#[non_exhaustive]
pub enum ImageFormat { Jpeg, Png, WebP, Gif }
#[non_exhaustive]
pub struct PreferredSizes {
    pub normal: ImageSize, pub small: ImageSize, pub medium: ImageSize, pub large: ImageSize,
}

#[derive(Debug, Clone, thiserror::Error)]
#[non_exhaustive]
pub enum ArtworkError { InvalidUrl, Download(String), Status(u16), Timeout, Busy, TooLarge, UnsupportedFormat, Decode(String), Storage(String), Cleared }

pub fn absolute_url(base: &str, url: &str) -> Option<String>;

impl MediaPlayerUpdate { pub fn artwork(self, artwork: &Artwork) -> Self; }
impl MediaItem { pub fn artwork(self, artwork: &Artwork) -> Self; }
```

Usage:

```rust
// Nothing to manage: as before.
update.image_url("https://images.example/cover.jpg");

// A hub that sends paths of its own server or full URLs.
if let Some(url) = absolute_url(&hub_address, &picture) { update = update.image_url(url); }

// The device pushes bytes.
let cover = integration.handle().artwork().load(bytes).await?;
player.update(MediaPlayerUpdate::new().title("So What").artwork(&cover)).await?;

// An item that was shown before: title and cover in one update.
let artwork = integration.handle().artwork().scoped("device-1");
if let Some(cover) = artwork.cached("track-1").await { update = update.artwork(&cover); }

// The user removed the device.
artwork.clear().await?;

// The usual case in an event loop: return at once, the latest track wins.
let covers = artwork.for_player(&player);
covers.show(
    ArtworkSource::from(ImageRequest::new(cover_url).header("X-Token", token).accept_invalid_certs(true))
        .or(app_icon_url)
        .or(include_bytes!("../icons/default.png").as_slice()),
);

// A page of albums.
MediaItem::new(album.id, album.title).artwork(&artwork.defer(album.cover_url));
```

## Decisions

### 1. An update carries a reference; the engine completes it per Remote

`artwork(&a)` stores the reference `uc-artwork:<name>/<size>` in the attribute map. When the engine sends
a message to a session, it replaces a reference in the four image attributes and in `thumbnail` with
`<base of the session>/artwork/<name>/<size>`. The base is kept with the link of the session, which the
transport creates when it accepts the connection; the core never sees it. This is string formatting, so
the engine stays without I/O (ADR 0002). The kept attributes hold the reference, so
comparing them, and answering `entity_states` after a reconnect through another address, work without
extra code.

It does not break the rule that the library never changes a driver's values: the reference is the
library's own, and any other string passes untouched. A foreign string that happens to look like a
reference only leads to a 404.

`intg://` becomes another base of a session, once the library can tell that a Remote reads the driver's
files. The cache already holds plain image files in the data directory. Deferred artwork would have to be
loaded first there.

Alternatives:

- **One address for all Remotes**, from a setting or the network interfaces. Rejected: wrong behind a port
  mapping, with several interfaces, and when one Remote uses the loopback address.
- **The driver asks for the URL.** Rejected: it depends on the Remote, would be kept by drivers, and
  fixes the form of delivery in the public API.

### 2. The `Host` header names the address

The base is the scheme of the listener and the `Host` header of the WebSocket request, checked to be a
valid host with an optional port. That is the address the Remote just used successfully, also through a
port mapping. Without it the local address of the socket is used. The host name of the machine is never
used. A driver on the Remote is bound to 127.0.0.1 and gets URLs with that address, which is right
because the UI runs on the same device; nothing outside the Remote can open them.

`ArtworkConfig::base_url` replaces this for all Remotes: for a proxy that changes the scheme or host, a
`.local` name the UI cannot resolve, or a UI on another machine than the core, such as with a simulator.
`UC_ARTWORK_BASE_URL` overrides the code, so that whoever runs a container can set it. The base is http or
https with a host and an optional port and path; user information, a query or a fragment is refused, a
slash at the end is dropped. `bind` reports an invalid one as `Error::InvalidEnvironment` or
`Error::InvalidSetting`. It stays off by default, because one address is rarely right for all Remotes.

### 3. Images are served on the WebSocket port

The transport reads the request head with `httparse`, at most 8 KiB and within the existing handshake
time. The bytes read are put in front of the stream again. A complete request without
`Upgrade: websocket` goes to `hyper`, which answers GET and HEAD and any other method with 405; everything
else goes to the WebSocket handshake as today, malformed requests included. This works the same over TLS. With the feature off, the code path is the one of
today.

`hyper` runs HTTP/1.1 without keep-alive. Once a request is recognised, its connection slot is given
back and one of 16 slots for artwork is taken. Only 8 of those requests may load their image: so one in
the cache is served while thumbnails of a slow server load.

Alternatives:

- **A second listener.** Rejected: the Remote assigns one port, and another can collide with other
  drivers and has to be opened and mapped.
- **`hyper` for all connections, with its upgrade.** Rejected: it replaces the handshake of every Remote
  to serve images.
- **`TcpStream::peek`.** Rejected: it does not work over TLS.
- **Writing the HTTP answer by hand.** Rejected in favour of an established crate, which `reqwest`
  brings anyway.

### 4. A URL is the default, base64 a choice

A Remote that has a WebSocket connection can reach the port, so the library has no case today in which it
must choose base64 by itself, except for an image that does not fit in the cache (decision 6). `Embedded` is for a proxy that passes only WebSocket. It is decided once at
start. The data URI is made while loading, so reporting stays synchronous. The
JPEG or PNG image of the cache is sent as it is. Over 128 KiB it is made a JPEG image with 80 % quality,
with transparent pixels on black, the background of the UI. It is never repeated for the other sizes, and not used for thumbnails over 32768 characters
(existing rule).

### 5. The key names the artwork

The name is the first 128 bits, in hex, of the SHA-256 of the key, the preferred size and a format
version of the cache. The key is the driver's, or the URL, or the bytes. So the URL is known before the
image is loaded (needed for `defer`), is stable after a restart, hides tokens, and changes when the
library changes its size. The cost: an image that changes behind one URL needs `with_key`; the
documentation of `load` says so. For a source with fallbacks the name covers all keys in order. Each
source is cached on its own, so a fallback never takes the place of the source before it.

In a scope, the hash of the scope comes first: `<scope>-<key>`. So `clear` finds the files of a scope after
a restart, when the keys are no longer known. Removing by a prefix of the key was rejected for that
reason: the prefix cannot be seen in a hash, and keys on disk could contain tokens.

Alternative: the hash of the content. Rejected: it is not known before loading, and needs an index from
source to content on disk.

### 6. The cache is files, the index is memory

`<data_dir>/artwork/<name>-<size>.jpg` or `.png`. At first use the directory is read once on a blocking
thread into an index of name, length and last use (the modification time). A use updates the index and the
file time. A file is written under a temporary name and renamed, without `fsync`: after a power loss an
image is loaded again. Empty and temporary files are removed at the start. The other sizes are made from
the normal one at the first request.

Without a usable directory, or with size 0, the same index holds the bytes, up to 8 MiB.

The store also remembers the 1000 most recently used sources, and those of artwork in use. With them it
loads deferred artwork, and artwork that was removed from the cache while a Remote still has its URL. A
deferred source keeps its bytes until it is loaded; a loaded one is remembered without the bytes of the
driver, so it can be loaded again only from a URL.

**The limit is kept, also when nothing can be removed.** The Remote may get a hard limit later, such as a
file system quota. An image is complete in memory before it is written, so its size is known and room is
made first:

1. Go through the index once, least recently used first. Skip what is in use, and what cannot be deleted,
   and go on until the new image fits.
2. It fits: write it. If the file system has no space or a quota is reached, make room for the image once
   more by removing others of at least its size, and try once again.
3. It does not fit, or the second try failed: log a warning and keep it nowhere. `load` returns artwork
   with the data URI of `Embedded`, so the entity update carries the image itself, with the rules of
   decision 4: at most 128 KiB, and only in `media_image_url`. The other sizes are sent as `null`, so that
   none of the previous artwork stays. Deferred artwork is answered from the loaded bytes.

The memory cache, used without a directory or with size 0, has the same rules for its 8 MiB.
An image in a message costs more than a URL, but only in this rare case, and it takes no storage: the
engine keeps it as the attribute of the entity until the next artwork.

This is best effort: one pass and one retry, no reservations, and the length of the files counts, not
their blocks. The same path is used for the other sizes of an image. At the first use the pass also
applies a limit that was lowered.

**Artwork in use is never removed to make room.** Bytes cannot be loaded again, and the Remote UI does
not ask again for an unchanged URL, so the image would stay away until the next item. The engine keeps
the attributes of all entities, so it knows the references in use. When an entity is added, updated or
removed, it reports the names that changed as an effect, and the store counts them under a short lock,
without I/O. Files and remembered sources with a count are skipped when room is made. `clear` removes artwork in use
as well: a driver removes the entities of a device first.

### 7. What is synchronous

`defer`, `PlayerArtwork::show`, `PlayerArtwork::clear`, `scoped` and the setters do no I/O: they change
memory or hand the work to a task, and their documentation says so. Everything that can touch a file or
the network is `async`, `cached` included, although it is usually answered from the index: the first call
reads the directory, and with base64 the image is read.

`cached` is for devices that push bytes, where the driver has only the key when an item starts. For a URL
`defer` already gives artwork for the same update. The Remote UI shows a new title at once and loads the
image afterwards, so the previous image can still be visible for a moment; what the lookup saves is
asking the device for the image again.

### 8. Image work is bounded and off the runtime

One image is decoded at a time, on a blocking thread. The limits of the `image` crate are set before
decoding. Scaling uses its Lanczos3 filter, JPEG output quality 85. The orientation of a photo is applied.
A JPEG or PNG that fits is kept byte for byte, which is what a device that scales by itself sends. A
larger one keeps its format when it is scaled, as the spec asks; WebP and GIF become PNG if they are
transparent, else JPEG.

### 9. Download with `reqwest`, in its own feature

`rustls-no-provider` uses the provider the driver installed (ADR 0007) and the certificates of the
operating system. A missing provider is checked first, with `rustls`, and reported as an error, because
`reqwest` would panic. `reqwest` brings `webpki-root-certs` (CDLA-Permissive-2.0) for wasm32 only;
`deny.toml` lists the targets the library is built for, so the check of licenses covers those, and its
allow list stays as it is. Two clients exist, created at first use: one that checks certificates and one that does not.
`reqwest` drops only well-known headers such as `Authorization` on a redirect to another host, so the
library follows redirects itself and drops all headers of the driver there.

A separate feature, because drivers that get bytes need neither an HTTP client nor TLS.

### 10. `PlayerArtwork` is a small task

`for_player` starts a task that reads the latest source from a `watch` channel. A new source or `clear`
drops the running load. Other users of the same source are not affected: a load shared by several
callers runs in its own task. After 1 second without a result the old image is cleared, counted from the first source that replaces it,
so that skipping through tracks does not extend it: long enough for
a cached or local image to replace it without flicker, short enough that a wrong cover does not stay.

A driver that sets `image_url` itself calls `clear` first, so that a late result does not replace it.

### Bounds

| What | Bound | When exceeded |
| --- | --- | --- |
| Download | 8 MiB, 10 s, 5 redirects | error |
| Downloads at a time | 4 | wait, within the 10 s; then an error that is not remembered |
| Source image | 4096 px per side, 64 MiB decoded | error |
| Decoding at a time | 1 | wait |
| Cache on disk | 100 MB, `UC_ARTWORK_CACHE_SIZE_MB` | least recently used removed, except artwork in use; if that is not enough, not written and sent as base64 |
| Cache in memory, if there is none on disk | 8 MiB | least recently used removed, except artwork in use; if that is not enough, sent as base64 |
| Remembered sources | 1000, with at most 16 MiB of image bytes | least recently used forgotten, except artwork in use (at most one per media player); its URL gives 404 if it is not cached |
| Remembered failures | 256, 60 s each | oldest forgotten |
| Request head | 8 KiB, 10 s | connection dropped |
| Served requests at a time | 16, of which 8 load their image, 30 s each | 503; dropped |
| Base64 image | 128 KiB | made a JPEG image; if that is over it too, `load` fails with `TooLarge` |

Worst case in memory: about 32 MiB of downloads and 70 MiB for the one image that is decoded, about
102 MiB together. Usual covers need a few MiB. The image takes its 64 MiB of pixels, and a copy reduced to
twice the preferred size, at most 3.5 MiB. The Lanczos filter then needs 16 bytes per pixel of the width times
the new height, at most 7 MiB, and the large image is freed before it. A photo is turned after it is scaled,
because turning copies the image. Measured for one 4096 x 4096 PNG image with alpha in a process that does
nothing else: 73 MB at most, 102 MB before this order (macOS, with its cache of freed large blocks off). The
permit for decoding is held by the thread that decodes, so a load that is dropped does not let a second
image decode while the first one still does.

## Risks / Trade-offs

**Failure modes**

- [The check for HTTP breaks the WebSocket handshake] → Everything that is not clearly a plain GET or HEAD
  goes the old way with the same bytes. `tests/server.rs`, `authentication.rs` and `tls.rs` run with
  `--all-features`; new tests split the request head into single bytes.
- [Downloads keep Remotes out] → Own slots, given back on recognition. Clients that send nothing hold a
  slot for 10 seconds, as today.
- [A slow source blocks a driver] → `show` and `defer` return at once; `load` ends after 10 s. The engine
  never waits for an image.
- [Shutdown during a download] → Served requests and loads end with the cancellation token of the
  driver; a half-written file has a temporary name.
- [The Remote is in standby] → Nothing special: it gets the URL when it wakes up, and the source can be
  loaded again if the image was removed.
- [The disk is full, a quota is reached, or it is read-only] → Room is made and writing tried once more;
  then the image is sent as base64, with a warning.
- [The images in use fill the cache] → New images are sent as base64, with a warning. Artwork in use
  stays. It takes hundreds of players, or a limit of a few MB.
- [A damaged cache file] → The length is checked against the index and the first bytes against the
  format; a wrong file is removed and loaded again.

**Trade-offs**

- [A JPEG image that was cut off is accepted] → The decoder shows the part that is there, and so do the
  UIs. A stricter check could refuse images that work. Damaged PNG data is refused.
- [One server that does not answer takes all 4 download slots] → Others wait at most 10 seconds and are
  not remembered as failed. A limit per server can follow if this is seen in practice.
- [Images are readable without the token of the driver] → A Remote downloads them without it. Names are
  hashes and nothing is listed.
  - A driver that runs on the Remote listens on 127.0.0.1, so only the device itself can reach them.
  - A driver on a server or in a container listens on the network. Someone there who knows or guesses a
    key can read that image. The harm is small, and the documentation says that artwork is not secret.
  - A random value of the installation in the name was rejected: it has to be stored, and without a
    writable directory every restart would change all URLs. A driver that wants it puts one into the
    scope.
- [Thumbnails from a listener with a self-signed certificate may not show] → Documented. The plain
  listener or a trusted certificate avoids it.
- [A host name ending in `.local` in the `Host` header may not resolve in the UI although the Remote
  connected with it] → To be checked on a Remote (task 6.3). If it fails, use the local address for such
  names. `base_url` is the way out until then.
- [A wrong `base_url` hides all artwork] → The driver logs the base it uses at the start.
- [The thumbnail of a media item that came as bytes cannot be loaded again once it is removed] → It gives
  404 until the user browses again. It takes over a thousand newer images at the default size.
- [More code in the binary] → Both features are off by default.

## Migration Plan

Additive, so there is nothing to migrate. Verification: unit tests for images, cache, sources, and the
engine (reference to URL); end-to-end tests with the Remote simulator and a local HTTP server with and
without TLS; all with `--no-default-features`, default features, `--all-features`, and `artwork` without
`artwork-download`. Then once on a Remote: a driver installed on it and one in a container.

Rollback: a driver turns the features off. The directory `artwork` can be deleted at any time.

## Settled by the maintainers (2026-12-16)

- The dependencies in `proposal.md` are approved.
- The variable is `UC_ARTWORK_CACHE_SIZE_MB`, and it overrides the code.
- Images are served without the token of the driver.
- A driver in the sandbox of the Remote can read the certificates of the operating system, so no root
  certificates are bundled.

## Open Questions

- The format of `intg://`, and how a driver learns that it can be used. It does not change the approach
  or the tasks.
