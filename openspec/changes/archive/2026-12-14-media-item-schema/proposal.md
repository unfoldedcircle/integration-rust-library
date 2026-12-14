# Proposal

## Why

Issue #30: the library sent the media items a driver's `MediaBrowser` returned without checking
them against the item schema of the Integration API (`BrowseMediaItem`). An empty title, a text
longer than allowed, or a thumbnail of megabytes reached the Remote as is. Items have to follow
the API: required fields set and with a value, texts not longer than allowed. A thumbnail that
is too large has to be removed, or a driver can send megabytes to the Remote. The number of items
of an answer was not bounded either: a browser that returns more than the page sends all of them.

The cover device classes `door`, `gate` and `window` are in the Integration API and in `uc_api`
v0.24.0, and both Remote UIs know them; the library did not offer them.

## What Changes

- Each item of a browse or search answer is put into the shape of the API before it is sent,
  with a warning for each change: texts cut to 255 characters, a too long class, type or
  thumbnail left out, empty optional texts left out, an item without a title or with a too long
  id left out. A browsed item that cannot be sent fails the request with 500.
- An answer has at most the items of the requested page.
- `CoverDeviceClass::Door`, `Gate` and `Window`.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `media-player`: media items within the limits of the API; at most a page.

## Impact

- Integration API: answers that follow the item schema.
- Public API: three variants of the `#[non_exhaustive]` `CoverDeviceClass`. No new crates.
