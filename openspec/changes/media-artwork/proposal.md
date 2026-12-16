# Proposal

## Why

A media player driver can only report its artwork as a string today: a URL the Remote downloads, or a
base64 image. That is enough when the device has a URL the Remote can open. It is not when the device
pushes image bytes, needs a header or token, has images that are too large, or uses a format the Remote
does not support. Drivers then write their own downloader, scaler, cache, HTTP server and protection
against late results. One driver ported to this library already runs a second HTTP listener on its own
port, and has no address to put in the URL when it runs behind a Docker bridge network.

## What Changes

Everything is opt-in. `image_url` and `thumbnail` stay as they are: the library never downloads,
changes or replaces a URL or a data URI that a driver sets with them.

- **Load an image**: `integration.handle().artwork()` returns an `ArtworkStore`. `load(source)` takes a
  URL, a request with headers, or bytes from the device, and returns an `Artwork` to report. It
  downloads within limits, converts WebP and GIF, scales to the preferred size and caches the result.
- **Report it**: `MediaPlayerUpdate::artwork(&artwork)` and `MediaItem::artwork(&artwork)`.
- **The library chooses how a Remote gets it.** By default this is a URL on the WebSocket port of the
  driver, with the host the Remote itself connected to, so no second port and no address setting is
  needed. Where that address is wrong, such as behind a reverse proxy, the driver or the new
  environment variable `UC_ARTWORK_BASE_URL` sets another. A driver can choose base64 instead. The planned files of the Remote's runtime
  (`intg://…`) can be added later without a change in drivers, because an `Artwork` never shows its URL.
- **Preferred sizes** come from the library (480 x 480 today), not from constants in drivers.
- **All size attributes**: a setting also reports the small, medium and large image. It only applies to
  URLs: base64 images are never sent more than once per update.
- **Cache** in the data directory, 100 MB by default, limited by the new environment variable
  `UC_ARTWORK_CACHE_SIZE_MB`.
  The limit is kept: an image that an entity reports is never removed to make room, and a new image that
  does not fit is not written but sent as base64, with a warning.
- **One store per device**: `artwork.scoped(device_id)` keeps the images and keys of devices apart, and its
  `clear` removes the images of a removed device.
- **Building blocks** for drivers that process images themselves: `fetch` (download only, optionally
  accepting invalid certificates) and `Image` (format, dimensions, scaling, base64).

Suggested additions, included because several of the surveyed drivers wrote them or have bugs without
them:

- **The latest image wins**: `ArtworkStore::for_player` gives a `PlayerArtwork`. `show(source)` returns
  at once, and a slow download for the previous track never replaces the image of the current one.
- **Deferred artwork**: `defer(source)` returns an `Artwork` without loading it. It is loaded when a
  Remote asks for it, so a browse page of 100 items answers immediately.
- **Fallbacks**: `source.or(other)`, such as the cover, then the app icon, then a bundled image.
- **Cache keys**: `with_key` for devices whose image URL never changes although the image does.
- **Lookup**: `cached(key)` gets artwork that was loaded before, without a download, to report it in one
  update with the title.
- **Remembered failures**: a source that failed is not requested again for a minute.
- **`absolute_url(base, url)`**: completes a server-relative path and leaves an absolute URL alone.

Considered and left out: a built-in placeholder image (the Remote UI shows its own), changing size
parameters in the URLs of specific services, and SVG and AVIF.

## Capabilities

### New Capabilities
- `artwork-images`: how a driver loads, scales, caches and keeps artwork current.
- `artwork-delivery`: how a Remote gets the artwork a driver reports.

### Modified Capabilities
- `media-player`: an update and a media item can carry artwork of the library.
- `environment-settings`: the size of the artwork cache and the base of artwork URLs follow the
  environment.
- `websocket-server`: the listener also answers requests for artwork, without taking connections from
  Remotes.

## Impact

**Integration API.** The change uses `entity_change`, `entity_states`, `media_browse` and
`media_search` with the existing fields `media_image_url`, `media_image_url_small`,
`media_image_url_medium`, `media_image_url_large` and `thumbnail`. No new message or API version is
needed, so a Remote that reports an older version gets the same values.

**Code.** New module `artwork`; changes in the transport (recognise HTTP requests), the engine (complete
the artwork URL per Remote), `media`, the media player entity, `env` and the builder. Not breaking.

**Features and new dependencies.** Two Cargo features, both off by default. The maintainers approved the
dependencies on 2026-12-16.

| Feature | Crate | License | For |
| --- | --- | --- | --- |
| `artwork` | `image` 0.25 (`jpeg`, `png`, `webp`, `gif` only) | MIT OR Apache-2.0 | decode, scale, encode |
| `artwork` | `hyper` 1 (`http1`, `server`), `hyper-util` (`tokio`), `http-body-util` | MIT | answer image requests |
| `artwork` | `httparse` 1 (already in the lock file) | MIT OR Apache-2.0 | recognise an HTTP request |
| `artwork` | `sha2` 0.11, `base64` 0.23 (already in the lock file) | MIT OR Apache-2.0 | cache names, data URIs |
| `artwork` | `url` 2 | MIT OR Apache-2.0 | `absolute_url`, checks of URLs |
| `artwork-download` | `reqwest` 0.13 (`rustls-no-provider` only) | MIT OR Apache-2.0 | download |

`artwork-download` includes `artwork`. A driver that only gets bytes or uses its own HTTP client does
not need it, and then has no TLS code for it. As for secure WebSocket (ADR 0007), the driver installs
the `rustls` crypto provider.

**Documentation.** A new chapter "Artwork" in the book, an example, the environment table of the
builder, and the changelog.
