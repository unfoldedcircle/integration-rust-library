# Design

## Context

Current State Analysis, measured at commit `14c2aaa` (`main`), paths relative to
`crates/ucr-integration/`:

- `count_on` (`src/engine/position.rs:72`) adds the whole seconds since `position_at` to
  `media_position` while the state is `PLAYING`, caps it at `media_duration`, and sets
  `media_position_updated_at` to the time of the send.
- `current()` (`src/engine/core.rs:366`) applies it to the attributes sent later: the
  `get_entity_states` response, the replay after standby and the state after a subscription.
- `EntityRecord::position_at` (`src/engine/core.rs:339`) and `Now` (`src/engine/position.rs:23`)
  exist only for it.
- `keep_pair` (`src/engine/position.rs:50`) sends the position and its time together; it adds
  the kept counterpart and changes no value.

## Goals / Non-Goals

**Goals:** the library never changes a value the driver reported; each position the Remote
receives has a time.

**Non-Goals:** interpolating the position in the library.

## Decisions

### Remove the interpolation

The Remote counts on from `media_position_updated_at`. Sent unchanged, the kept pair gives the
Remote what it needs to show the current position at any time. `count_on`, `current()`,
`position_at` and the instant of `Now` go; the core keeps the wall-clock time of the input for the
added time.

### Add a missing time to a new position

When an update of a media player has a numeric `media_position` that differs from the kept one
and no `media_position_updated_at`, the library adds the time it received the update, in the
format it already writes (`2026-12-11T10:00:00.250Z`). The same applies to the initial
attributes of an entity. A position equal to the kept one gets no time: drivers that send all
attributes with each update would otherwise restart the Remote's count with every change of
another attribute. A driver that starts new media at the same position reports a new time, as
the docs say.

## Risks / Trade-offs

- A driver that never sends a time and reports a position late gets the time of receipt, which
  is what the Remote assumed so far.

## Verification

- Unit tests: the added time for a new position, none for the same one, one with a time, other
  types; kept attributes sent unchanged in the response and after standby.
- `tests/media.rs`: the response later is unchanged; a new position without a time gets one.
