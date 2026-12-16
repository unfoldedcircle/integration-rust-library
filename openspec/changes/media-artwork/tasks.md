# Tasks

Phases 2 and 3 touch different files and can run in parallel after phase 1. Phase 4 needs both. Phase 5
needs phase 4. Every phase that adds public items adds their rustdoc with compiled examples and its
`CHANGELOG.md` entry under `### Added`. The limits are in the table "Bounds" of `design.md`.

## 1. Dependencies

- [x] 1.1 `Cargo.toml`, `crates/ucr-integration/Cargo.toml`: the features `artwork` and `artwork-download` with their optional dependencies; `cargo check` passes with each feature alone, and `cargo +1.92.0 check --lib --all-features` passes
- [x] 1.2 `cargo deny check licenses sources` passes with all features; a license that is not allowed yet goes to the maintainers, not into `deny.toml`

## 2. Images, sources and cache (`src/artwork/`, `src/env.rs`)

- [x] 2.1 `artwork/image.rs`: `Image`, `ImageFormat`, `ImageSize`, `PreferredSizes`, `ArtworkError`; unit tests for format detection, `fit` (aspect ratio, never larger, unchanged bytes, orientation), WebP with and without transparency, GIF, an image that claims 50000 x 50000 pixels, truncated data, base64 and data URI
- [x] 2.2 `artwork/source.rs`: `ArtworkSource` with `with_key` and `or`, the names with scopes, `absolute_url`; unit tests for stable and different names, the same key in two scopes, fallback names, and `absolute_url` with paths, absolute URLs, a path without a leading slash, `//host` and other schemes
- [x] 2.3 `artwork/cache.rs`: files with index, removal of the least recently used, counts of artwork in use, removal of a scope, memory cache; unit tests for a restart, the limit, an oldest image that is in use or cannot be deleted, only images in use left, no space on the first and on both tries, a lowered limit, the memory cache full, each with the base64 artwork of `load`, a scope removed after a restart, size 0, a read-only directory, leftovers and a damaged file
- [x] 2.4 `artwork/download.rs` (feature `artwork-download`): `ImageRequest` and the two clients; tests against a local server for size, time, status, redirects with and without headers, a self-signed certificate, a missing crypto provider, and no secrets in the error text
- [x] 2.5 `artwork/mod.rs`: `ArtworkStore` with `load`, `defer`, `cached`, `scoped`, `clear`, `fetch` and `preferred_sizes`, one download per source, remembered sources and failures, fallbacks; unit tests for each, `clear` during a load and `cached` without a request included, with a paused clock where time matters
- [x] 2.6 `src/env.rs`: `UC_ARTWORK_CACHE_SIZE_MB` and `UC_ARTWORK_BASE_URL`; unit tests for not set, empty and invalid values, the size `0`, and a base with a port, a path, a slash at the end, user information and a query

## 3. HTTP on the WebSocket port (`src/transport.rs`, `src/transport/`)

- [x] 3.1 Read the request head and put it back in front of the stream; unit tests with the head in single bytes, over 8 KiB, malformed, and with `Upgrade` in other letter cases and in a list
- [x] 3.2 Serve GET and HEAD with `hyper` from a lookup function: status codes, content type, length and cache headers; own slots and time limit; tests for 200, 404, 405, 502, 503, a path with `..`, and a Remote that connects while all download slots are taken
- [x] 3.3 Pass the base address (scheme and checked `Host` header, else the local address) with the link of the session; unit tests for a name, IPv4, IPv6, a port, an invalid and a missing header
- [x] 3.4 The existing tests of `tests/server.rs`, `tests/authentication.rs` and `tests/tls.rs` pass unchanged with and without the feature

## 4. Delivery (`src/engine/core.rs`, `src/media.rs`, `src/entity/media_player.rs`, `src/integration.rs`)

- [x] 4.1 `Artwork`, `MediaPlayerUpdate::artwork`, `MediaItem::artwork`, `ArtworkConfig`, `ArtworkDelivery`; unit tests for one size, all sizes, base64, base64 with all sizes, base64 of deferred and of too large artwork, base64 after a URL with all sizes
- [x] 4.2 The engine completes references per session in `entity_change`, `entity_states`, the new subscription, the end of standby, and browse and search answers; unit tests for each with two sessions on different addresses, and for strings of the driver that stay as they are
- [x] 4.3 The engine reports the artwork in use when an entity is added, updated, cleared or removed, also with its device; unit tests for each, for two entities with the same artwork, and for a deferred source that stays remembered
- [x] 4.4 `IntegrationBuilder::artwork` and `IntegrationHandle::artwork`, `ArtworkConfig::base_url`, the variables in the table of `bind`, and the end of all loads at shutdown; unit tests for the order of environment, code and default, and for a set base with two sessions
- [x] 4.5 `tests/artwork.rs` with the Remote simulator: load, report and download over HTTP and HTTPS; a restart with the same URL; a deferred browse page; the image of a player after the cache was filled; `contract.rs` checks the messages against the schemas

## 5. The artwork of a player (`src/artwork/player.rs`)

- [x] 5.1 `PlayerArtwork` and `ArtworkStore::for_player`; tests with a paused clock for a late result, `clear` while loading, the same source again, the clearing after 1 second and after a failure, a removed entity, and dropping it

## 6. Documentation and integration

- [x] 6.1 `docs/book/artwork.md` with its entry in `SUMMARY.md`: which way to choose (pass the URL through first), keys, a scope per device and its removal, which calls are synchronous, deferred artwork, base64, the address in the URL and when to set `base_url`, what is public, and the crypto provider; links from `media-players.md`, `porting.md` and `packaging.md`
- [x] 6.2 Example `artwork` (feature `artwork-download`) with imaginary products, and deferred artwork in the example `media_browse` or a reason in the pull request why not; both build and run against the Remote simulator
- [ ] 6.3 Check on a Remote: a driver installed on it, one in a container with a mapped port, one reached by a `.local` name, and thumbnails from a listener with a self-signed certificate; results go into `design.md`
- [x] 6.4 Run the verification lines of `openspec/config.yaml`, also with `--features artwork` alone, and `openspec validate --changes --strict`; all pass

## Workflow follow-up

- Archive the change after its pull requests have merged to `main`.
- Propose `intg://` delivery as its own change once the runtime defines it.
- Tell the maintainers of the surveyed drivers which of their code the feature replaces.
