# Design

## Context

Current State Analysis, measured at commit `855d477` (`main`), paths relative to
`crates/ucr-integration/src/`:

- `MediaPlayerUpdate` has no setters for `media_image_url_small|medium|large`,
  `play_media_action` and `search_media_classes` (`entity/media_player.rs:315-460`); `set` is
  private.
- `Entity<MediaPlayer>` sets `simple_commands` and `volume_steps`, not `stable_id_support`
  (`entity/media_player.rs:79-100`).
- `Paging`, `BrowseRequest` and `SearchRequest` are `#[non_exhaustive]` without constructors
  (`media.rs:80-128`).
- `WirePaging::checked` refuses a limit over 100 (`media.rs:325-330`).
- `erase` sends the items as returned (`media.rs:440-460`).
- `ButtonState` has `Available` and `Unavailable` (`entity/button.rs:37-45`).

## Goals / Non-Goals

**Goals:** the points of the proposal.

**Non-Goals:** 30-M1; a generic option or attribute setter.

## Decisions

- **Typed setters, no generic one.** A generic setter would bypass the names and formats the
  library guarantees.
- **`StableIds` per operation.** The bit field has two bits per operation, and "always" makes
  "on request" moot, so an enum of three values per operation covers every meaningful value.
- **Strip, don't refuse, deeper nesting.** Refusing would turn a display flaw into a failed
  request for the user; a warning reaches the driver author.
- **Limit over 100 is 100.** The pagination of the answer says 100, so the Remote sees the
  effective page size. Page 0 and limit 0 stay 400.
- **Constructors with defaults, fields stay public.** A test sets the fields it needs.

## Failure-Mode Analysis

| Failure | Behaviour |
|---|---|
| A Remote asks for 500 items | The browser is asked for 100; the pagination says 100. |
| A browser returns grandchildren | They are left out with a warning. |
| A driver sets no stable id support | The option is not sent; the API default is "always". |

## Risks / Trade-offs

- [A Remote that relied on 400 for large pages] → None known; the API sets no maximum.

## Migration Plan

None.

## Open Questions

None.
