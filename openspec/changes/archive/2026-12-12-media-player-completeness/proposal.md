# Proposal

## Why

Issues #21, #24 and #30 list parts of the media player the SDK leaves out or gets wrong:

- Attributes and options of the API have no setter: the three image sizes, `play_media_action`
  (required with its feature), `search_media_classes`, and `stable_id_support`, to which the
  docs of `BrowseRequest` point.
- A `MediaBrowser` cannot be unit-tested: requests cannot be built outside the crate.
- The doc example numbers album ids per page, against the stable-id rule beside it; doc
  examples use `MUSIC` and `ALBUM`, while the API's values are lowercase.
- Nesting deeper than one level is not allowed by the API, but is sent as it is.
- A page size over 100 is answered with 400; the API sets no maximum.
- A button cannot report `UNKNOWN`, a common entity state.

## What Changes

- `MediaPlayerUpdate::{image_url_small, image_url_medium, image_url_large,
  play_media_actions, search_media_classes}`.
- `Entity<MediaPlayer>::with_stable_ids(browse, search)` with `StableIds::{Always,
  OnRequest, Never}`.
- `Paging::new`, `Paging: Default`, `BrowseRequest::new`, `SearchRequest::new`.
- Children of children and of search results are left out with a warning.
- A limit over 100 is 100.
- `ButtonState::Unknown`.
- Doc fixes: the example ids, lowercase media types.

Not in this change: what `pagination.limit` of an answer means (30-M1), which the API
contradicts; it waits for upstream.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `media-player`: setters, request constructors, nesting, page size.
- `entity-kinds`: the unknown button state.

## Impact

- Public API: additions only.
- No new crates.
