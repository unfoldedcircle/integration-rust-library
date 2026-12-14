# Design

## Context

Current State Analysis, measured at commit `035a009` (`main`), paths relative to
`crates/ucr-integration/`:

- `MediaItem` (`src/media.rs:196-329`) takes any text; `MediaItem::new` accepts an empty title.
- `erase` (`src/media.rs:499-528`) serializes what the browser returns. It only removes the
  items of children and search results (`drop_items`, `:489-493`).
- The request's page size is limited to 100 (`src/media.rs:390`), the answer is not.
- The schema (asyncapi `BrowseMediaItem`, `:2481-2549`): `media_id` and `title` required;
  `title`, `subtitle`, `artist`, `album` with `minLength: 1`, `maxLength: 255`; `media_id`,
  `media_class`, `media_type` with `maxLength: 255`; `thumbnail` with `minLength: 1`,
  `maxLength: 32768`.
- `CoverDeviceClass` (`src/entity/cover.rs:83-92`) has blind, curtain, garage and shade.

## Goals / Non-Goals

**Goals:** every item that is sent is valid for the schema; an answer is bounded in size.

**Non-Goals:** checking items when they are built (the builder stays infallible); the search
filters `artist` and `album`, which the entity doc has not decided yet.

## Decisions

### Checked when sent

One place, the answer, covers every item, whatever the browser built. As for setup pages, a
value that does not fit is limited or left out with a warning instead of failing the request:
the Remote still gets the rest.

- **A text for the user** (title, subtitle, artist, album) is cut to 255 characters: a cut title
  still names the item.
- **An identifier or a URL** (class, type, thumbnail) is removed: cut, it would name something
  else. A thumbnail over 32768 characters is removed, so that a driver cannot send megabytes.
- **An empty optional text** is not set.
- **An item that cannot be sent**: no title, or an id over 255 characters, since a cut id would
  play other media. It is left out. The browsed item itself cannot be left out: the request
  fails with 500.

Lengths count characters (Unicode scalar values), as JSON Schema's `maxLength` does.

### At most a page

Items that can be sent are kept up to the page size of the request (at most 100), so an answer
is bounded: about 100 × 34 KB. The pagination's `limit` counts what is sent.

### Cover classes

The three variants map to `uc_api::CoverDeviceClass`, which has them since v0.24.0.

## Verification

- Unit tests: an item over every limit and one at every limit; an item without a title and one
  with a too long id; an empty id is allowed.
- A browser that returns an untitled child and 20 items for a page of 5, a search with 200 items,
  and an untitled browsed item.
- The cover device class test with the new classes.
