# Proposal

## Why

The media player is the entity type of every audio and video driver, and the largest: 46
features, 57 commands, 24 attributes, and the media browsing and search requests that only it
answers. Through `Raw` a driver writes all of those names as strings and gets the browse and
search requests not at all: they are answered as unsupported.

## What Changes

- A typed entity kind `MediaPlayer` with its features, device classes, options, states, a typed
  attribute update and typed commands. Commands of the entity's `simple_commands` option reach
  the handler by their name.
- Media browsing and search: a driver implements `MediaBrowser` for a media player; the library
  parses the `browse_media` and `search_media` requests, applies the paging defaults, runs the
  browser off the engine with a deadline, and builds the `media_browse` and `media_search`
  responses with their pagination.
- Public API added: `entity::{MediaPlayer, MediaPlayerFeature, MediaPlayerDeviceClass,
  MediaPlayerState, MediaPlayerUpdate, MediaPlayerCommand, RepeatMode, PlayAction}`; module
  `media` with `MediaBrowser`, `BrowseRequest`, `SearchRequest`, `Paging`, `MediaItem`,
  `BrowseResult`, `SearchResult`; `IntegrationHandle::add_media_player` and
  `DeviceHandle::add_media_player`.

Not in this change: typed kinds for `remote`, `ir_emitter` and `webview`, which stay on `Raw`.

## Capabilities

### New Capabilities

- `media-player`: the media player entity, its commands, and browsing and searching its media.

### Modified Capabilities

None.

## Impact

- Integration API 0.20.0: entity type `media_player` (`doc/entities/entity_media_player.md`),
  the requests `browse_media` and `search_media` and the responses `media_browse` and
  `media_search`. The specification names `media_browse` as the response of `search_media` in
  one place and defines `media_search` for it in another; the library sends `media_search`, as
  the Python library does.
- No new dependencies. Additive.
