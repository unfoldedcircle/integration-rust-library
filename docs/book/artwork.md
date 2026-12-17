# Artwork

A media player shows the image of what it plays, and a media item a thumbnail. The Remote downloads them from a URL,
or reads a base64 data URI from the message. This chapter shows when a driver needs the library for that, and how it
loads, scales, caches and serves images. It needs the feature `artwork`; downloads from URLs need
`artwork-download`.

The example [`artwork`](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/crates/ucr-integration/examples/artwork.rs)
is a media player whose covers come from bytes, from a URL and from a path of a device.

## Which way to choose

1. **The device has a URL the Remote can reach:** pass it through with `MediaPlayerUpdate::image_url` or
   `MediaItem::thumbnail`. No feature is needed, and nothing is downloaded or changed. This stays the first choice.
2. **The device sends bytes, has a URL the Remote cannot reach, or needs a token:** load the image with the store of
   the library. It scales the image to the size the Remote shows, keeps it in a cache and serves it on the port of
   the driver.
3. **A page of media items with many thumbnails:** defer the artwork. The library answers the page at once and loads
   an image only when a Remote requests it.

A URL or data URI the driver sets itself is never touched, also with the feature on.

## Loading artwork

`IntegrationHandle::artwork()` returns the `ArtworkStore`. `load` takes the bytes of an image, an `Image`, a URL or
an `ImageRequest`, and returns the `Artwork` to report:

```rust
let cover = integration.artwork().load(bytes).await?;
player
    .update(MediaPlayerUpdate::new().title("So What").artwork(&cover))
    .await?;
```

The Remote gets `http://<address>/artwork/<name>/<size>`. An update with the same artwork sends nothing new, as with
any other attribute.

JPEG, PNG, WebP and GIF (its first frame) are read. An image larger than 480 x 480 is scaled down, keeping its aspect
ratio; a smaller JPEG or PNG is kept byte for byte. WebP and GIF become PNG if they are transparent, else JPEG. An
image over 4096 pixels on a side, a download over 8 MiB or one that takes more than 10 seconds is an error, and no
attribute changes.

### Keys

The library loads a source once. A source with the same key gives the cached image, also after a restart, and the URL
stays the same, so a Remote does not download it again. The key is the one set with `with_key`, else the URL, else the
bytes:

```rust
// The device reuses the URL for every track: the track names the image.
let source = ArtworkSource::from("http://192.0.2.5/now_playing.jpg").with_key(track_id);
```

An image that changes behind the same URL needs a key. `or` adds a fallback: the first source that loads is used.
`cached(key)` returns artwork that is in the cache without loading anything.

### A scope per device

A driver with several devices gives each its own scope, so that the same key on two devices names two images, and the
images of a removed device can be removed:

```rust
let artwork = integration.artwork().scoped(device_id);
// When the device is removed, after its entities:
artwork.clear().await?;
```

`clear` also removes images that an entity still reports: remove the entities first.

### Deferred artwork

`defer(source)` returns artwork without loading it. A browse answer with 50 thumbnails goes out at once; each image is
loaded when a Remote requests it. The library remembers the 1000 most recently used sources and those of artwork in
use; a request for a source it forgot is answered with 404, and the Remote shows no image.

```rust
let item = MediaItem::new(id, title).artwork(&artwork.defer(cover_url));
```

### The image of a player

The image of the current track loads while the next track may already start. `for_player` returns a
`PlayerArtwork` that reports only the latest source: `show(source)` returns at once, and a slow image of the previous
track never replaces the one of the current track. If the new image does not load within a second, or fails, the
previous one is cleared. `show` can be called with every event of the device: it loads a source once, brings the image
back after a `clear_media`, and tries a source that failed again after a minute.

```rust
let covers = integration.artwork().for_player(&player);
// In the event loop of the device:
covers.show(cover_bytes);
```

A driver that sets `image_url` itself for the same player calls `covers.clear()` first.

### Which calls are synchronous

`defer`, `scoped`, `for_player`, `preferred_sizes`, `PlayerArtwork::show` and `clear` do no I/O and can be called
anywhere. `load`, `cached`, `clear` of the store and `fetch` are `async`: they read and write files or the network.

### A device that scales itself

`preferred_sizes()` returns the sizes the Remote shows. `fetch(request)` downloads an image without scaling or
caching it, from its URL as it is, and `Image::fit`, `to_base64` and `to_data_uri` work with it directly, for example for the image of a
setup page. `absolute_url(base, path)` completes a path such as `/api/image/1` with the address of the device.

## The address in the URL

Each Remote gets URLs with the address it connected to: the `Host` header of its request, else the local address of
the connection. This needs no setting on the Remote, on another host and in a container with a mapped port. If the
Remote connects with a `.local` name and shows no artwork, set the base to an address.

Set `ArtworkConfig::base_url` or the environment variable `UC_ARTWORK_BASE_URL` when a proxy sits in between, such as
`https://nas.example:8443/driver`. Every URL then starts with it. The variable wins over the code; `bind` refuses a
base that is not an http or https URL with a host, or that has user information, a query or a fragment.

## Base64

`ArtworkConfig::delivery(ArtworkDelivery::Embedded)` sends a data URI in the message instead of a URL, for a
proxy that passes only WebSocket. Only the normal size is sent. `load` fails with `ArtworkError::TooLarge` for an image
that is over 128 KiB even as a JPEG image, so you can show an icon of your own; deferred artwork is not sent at all. With the default, an image that does not fit in the cache is sent as base64 as well, with a warning.

## The cache

The images are files in `artwork` in the [data directory](packaging.md#the-environment-variables), or in the directory
of `ArtworkConfig::cache_dir`. They may take 100 MB by default; `cache_size_mb` or `UC_ARTWORK_CACHE_SIZE_MB` sets
another limit, and the variable wins. The least recently used images are removed to make room, never one that an
entity reports. A limit of 0, or a directory that cannot be written, keeps at most 8 MiB in memory instead.

## What is public

The library answers `GET` and `HEAD` for `/artwork/...` on the port of the driver, plain or with TLS, without the token
of the driver: the Remote downloads images without it. Anyone who can reach the driver and knows the URL of an image can
read it. Names are random-looking hashes, but they are computed from the key or the URL of the image: who knows these
can compute the name. Nothing else is served, but don't load images that must stay secret. A request for an image never
makes the driver contact a URL that the driver did not pass to the store.

Log lines and errors name a URL without its user information, query and headers, so a token in them stays out of the
log.

## Downloads and the crypto provider

`artwork-download` uses `reqwest` with rustls and no crypto provider of its own, as the feature `tls` does. Install
one before the first download, once at the start of `main`, also if all URLs are http:

```rust
rustls::crypto::aws_lc_rs::default_provider()
    .install_default()
    .expect("no other provider is installed");
```

Without it, every download fails with `ArtworkError::Download`. The certificates of the system are needed for https
only. `ImageRequest` adds headers, such as a token,
and `accept_invalid_certs(true)` accepts a self-signed certificate of a device. Redirects are followed up to five
times; headers are dropped when a redirect leads to another origin: another scheme, host or port.

## Images at their size

Many media servers deliver an image at a requested size, but the URL a driver gets usually asks for the original, often
a poster of several megapixels. Before a download, the library asks for the normal size (480 x 480) when a size rule
knows the server. These are built in and on by default:

| Server | URL | What changes |
| --- | --- | --- |
| Plex | path with `/photo/:/transcode` | `width` and `height`, scaled down together |
| Jellyfin, Emby | path ending in `Items/<id>/Images/<type>` or `…/<index>` | `maxWidth` and `maxHeight` |
| Google's image servers | host under `googleusercontent.com` or `ggpht.com`, `=s<n>` or `=w<n>-h<n>` suffix | the size options |
| YouTube thumbnails | `i.ytimg.com/vi/<id>/sddefault.jpg` | `hqdefault`, the same picture smaller |

A rule only lowers a size the URL asks for; a URL that asks for no size is left alone. YouTube's `maxresdefault` is
kept: `hqdefault` has black bars above and below a widescreen video, and the Remote would show them.

If the request at the size fails, the original URL is loaded, unless the server did not answer within the download time.
The image keeps the name of its original URL or key, so `cached(url)` finds it, and a changed rule does not change its
name. The headers of an `ImageRequest` and `accept_invalid_certs` go with the rewritten request only if it has the
origin of the original URL. Debug logs show the rewrite and a fallback, without the query of the URLs.

A driver adds rules for its own servers with `ArtworkConfig::size_rule`, a `SizeRule` or a closure. Its rules run
before the built-in ones; the first that returns `Some` decides, and the URL itself means "as it is", which exempts a
URL from the built-in rules. `builtin_size_rules(false)` turns the built-in ones off.

```rust
use ucr_integration::artwork::{ArtworkConfig, ImageSize, Url};

// A media server of the driver's devices that takes `?size=`.
let config = ArtworkConfig::new().size_rule(|url: &Url, size: ImageSize| {
    if url.path().starts_with("/art/") {
        let mut url = url.clone();
        url.set_query(Some(&format!("size={}", size.width.max(size.height))));
        Some(url)
    } else {
        None
    }
});
```
