# Proposal

## Why

#180: with `artwork-download` the library downloads an image from its URL and scales it to the
normal size (480 x 480). Many media servers can deliver an image at a requested size, but the URL
a driver gets usually asks for the original, often a poster of several megapixels. The library
downloads megabytes to keep 480 pixels. A driver can rewrite the URL itself, as the Python Android
TV driver does for Plex, but then every driver repeats the same rules and has to know the size the
library uses.

## What Changes

- Before a download the library asks for the image at the normal size when a size rule knows how
  for the URL. The original URL is the fallback.
- Built-in rules, on by default: Plex transcode URLs (`width`, `height`), Jellyfin and Emby image
  URLs (`maxWidth`, `maxHeight`), the size suffix of Google's image servers (`=s<n>`,
  `=w<n>-h<n>`), and YouTube thumbnails (`sddefault` to `hqdefault`).
- `SizeRule`, a trait with a blanket implementation for closures, and
  `ArtworkConfig::size_rule(rule)` / `ArtworkConfig::builtin_size_rules(bool)`. `artwork::Url`
  re-exports the URL type of the rules.
- The name of an image stays that of its original URL or key; headers and the choice about
  certificates go with the rewritten request only on the same origin.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `artwork-images`: images are requested at the size the library needs.

## Impact

- API: additive, behind `artwork-download`. Loads of URLs on the servers of the built-in rules
  request a smaller image than before; `ArtworkStore::fetch` is unchanged.
- Code: `artwork/size.rs` (new: the trait, the rules), `artwork/mod.rs` (configuration, load with
  fallback), `artwork/download.rs` (the request for another URL); tests in these files.
- Docs: the artwork chapter of the book, CHANGELOG.
