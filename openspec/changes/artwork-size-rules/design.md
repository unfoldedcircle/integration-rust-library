# Design

## Context

- `ArtworkStore` loads one size of each image, the normal one (`Size::Normal`, 480 x 480,
  `crates/ucr-integration/src/artwork/delivery.rs:131`); the smaller sizes are made from it.
  `Inner::fetch_and_fit` (`artwork/mod.rs:707`) downloads a `Origin::Request` with
  `Downloader::get` (`artwork/download.rs:110`) and fits it with `Image::fit`, which keeps the
  aspect ratio and never enlarges (`artwork/image.rs:246`).
- The name of an image comes from the key of its source item: `url:<url>` or `key:<key>`
  (`artwork/source.rs:183`). Failures are remembered by that name for a minute
  (`artwork/mod.rs:742`).
- `Downloader::follow` sends the headers of a request only to the origin of its first URL
  (`artwork/download.rs:154`).
- The Python Android TV driver rewrites Plex transcode URLs (`get_resized_image_url` in
  `src/external_metadata.py`, size 480): both `width` and `height` scaled down proportionally, a
  single one set to 480.

## Goals / Non-Goals

**Goals:** fewer and smaller downloads from well-known media servers; one place for the rules; a
driver can add rules for its own servers and turn the built-in ones off; nothing gets worse when a
rule is wrong.

**Non-Goals:** rewriting for `ArtworkStore::fetch`, which returns the image as the server has it; rules
for URLs that ask for no size today (a Plex library URL, a Google URL without suffix); public
built-in rules for drivers to compose.

## Decisions

- **The size asked for is the normal size,** the largest the store keeps. A rule gets it as an
  `ImageSize` box, so a later change of the preferred size needs no change of the rules.
- **Rules:** `SizeRule::rewrite(&self, url: &Url, size: ImageSize) -> Option<Url>`, implemented for
  every `Fn(&Url, ImageSize) -> Option<Url> + Send + Sync + 'static`. The driver's rules run first,
  in the order added, then the built-in ones. The first rule that returns `Some` decides; a result
  equal to the URL means "as it is", so a driver rule can exempt a URL from the built-in rules. A
  result that is not an http or https URL is ignored. `Url` is the type of the `url` crate,
  re-exported as `artwork::Url`, so a driver needs no dependency of its own.
- **Built-in rules,** each only lowers a size the URL asks for; a size already within the box stays:
  - **Plex:** a path that contains `/photo/:/transcode`. `width` and `height` scaled down by one
    factor to fit the box, which keeps the aspect ratio. A single one is lowered to the box; none:
    no rewrite. Unlike the Python rule, a smaller value is never raised.
  - **Jellyfin and Emby:** a path that ends in `Items/<id>/Images/<type>` or with an index after it,
    with any prefix (`/emby`, a base path), case ignored. `maxWidth` and `maxHeight` (name case
    ignored) set to the box, or lowered to it.
  - **Google:** a host under `googleusercontent.com` or `ggpht.com` whose last path segment has a
    `=` suffix with `s<n>`, `w<n>` or `h<n>` options. `s` lowered to the longer side of the box,
    `w` and `h` scaled down by one factor; `0` (the original) counts as larger than the box. Other
    options (`-c`, `-rw`) stay. A URL without such a suffix is left alone.
  - **YouTube:** `i.ytimg.com` and `img.youtube.com`, `/vi/<id>/sddefault.jpg` and
    `/vi_webp/<id>/sddefault.webp` to `hqdefault`, when the box is at most 480 wide or 360 high.
    `maxresdefault` and `hq720` are not rewritten: `hqdefault` and `sddefault` are 4:3 with black
    bars above and below a 16:9 video (45 and 60 rows, checked on a real thumbnail), which `fit`
    keeps, while the 1280 x 720 ones have none. `sddefault` to `hqdefault` is the same picture,
    smaller.
- **The query is edited, not rebuilt:** only the parameters of the rule are replaced or appended;
  the other pairs keep their exact bytes, so a nested `url=` of Plex or a token is not re-encoded.
- **Fallback:** if the rewritten request fails to download or to decode, the original URL is
  loaded, except after `Timeout` (the server did not answer within 10 s; the original from the same
  server would double the wait of a Remote) and `Busy`. Only the result of the original counts as
  the failure of the source.
- **The name stays:** the rewrite happens inside the load; the source item, its key and so the
  image's name and `cached(url)` are those of the original URL. A rule that changes does not
  orphan cached images.
- **Headers and certificates:** the rewritten request carries the headers and
  `accept_invalid_certs` of the `ImageRequest` only if it has the origin of the original URL;
  otherwise it is a plain request. Redirects then follow the existing rule.
- **Logging:** at debug level, the rewrite and a fallback, with URLs redacted as today (no user
  information, no query).

## Risks / Trade-offs

- A server that matches a pattern but means something else: an unknown parameter is usually
  ignored, and an error falls back to the original.
- A slow transcode that times out is not retried with the original.
- A panicking driver rule fails the load like a panicking decoder: the load ends with an error.
