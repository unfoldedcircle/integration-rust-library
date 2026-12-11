# Design

## Context

Current State Analysis, measured at commit `8422da7` (`feat/connection-supervisor`), paths
relative to `crates/ucr-integration/`:

- The core keeps the latest attributes of an entity (`EntityRecord::attributes`,
  `src/engine/core.rs:305`) and sends them as they are in `entity_states`
  (`src/engine/core.rs:1275`) and after standby (`src/engine/core.rs:1433`).
- An update is reduced to the attributes that differ from the kept ones
  (`src/engine/core.rs:563`).
- The core has no clock: it is a function from an input to effects (ADR 0002).
- `MediaPlayerUpdate::position` and `position_updated_at` (`src/entity/media_player.rs:365`,
  `:372`) set the two attributes; the time is text the driver formats.
- 386 tests with the default features.

The Integration API documents `media_position_updated_at` as the "optional timestamp when
`media_position` was last updated".

## Goals / Non-Goals

**Goals:** a Remote that wakes up shows the right position without work in the driver; the
pair of position and time is never split.

**Non-Goals:** a general hook for a driver to give fresh attributes for a send; groups of
attributes for other entity types; the speed of the playback.

## Decisions

### The library counts on, in the message only

For a media player in the state `PLAYING`, a kept `media_position` is sent as
`position + whole seconds since it was reported`, at most `media_duration` when that is a
positive number. The kept attributes do not change, so nothing accumulates.

"Reported" is the last time the state, `media_position` or `media_position_updated_at` of
the entity changed. Changes count and not each report, because drivers often report all
attributes with each update: a volume change must not restart the count with an old
position. A change of the state counts, because the position starts to run when the media
starts to play.

If the entity has `media_position_updated_at`, the message has the time of the send in its
place, as UTC with milliseconds (`2026-12-11T10:00:00.000Z`, the form of the API
documentation). The pair stays true whether a Remote counts from the time it received the
position or from the timestamp.

Alternative: a hook that asks the driver for fresh attributes before a send (the other
option the report names). Rejected for now: the answer to `get_entity_states` would have to
wait for driver code, and the position is the only attribute known to age.

Alternative: leave a pair with a timestamp alone, since a Remote can count from the
timestamp. Rejected: it relies on the clocks of the device, the driver and the Remote
agreeing, and both reporting drivers do not rely on it.

### The core is given the time

`Core::set_now(Now)` with a monotonic instant (for the count) and the wall clock (for the
timestamp). The engine loop sets it before each input. Tests set it to chosen values. The
core stays free of I/O.

### The pair

In an update of a media player, if `media_position` or `media_position_updated_at` is among
the changed attributes and the entity has both afterwards, both are sent. The rule lives
with the counting in `src/engine/position.rs`, the one place of the engine that knows
attribute names of an entity type.

Alternative: named groups an entity kind declares. Rejected until a second group exists.

### The timestamp is formatted by hand

Days since 1970 to a civil date is a dozen lines of integer arithmetic; a date crate for it
would be a new dependency.

## Failure-Mode Analysis

| Failure | Behaviour |
|---|---|
| `media_position` is not a whole number, or missing | Sent as kept. |
| `media_duration` is missing, zero or not a number | No upper bound. |
| The wall clock is before 1970 or jumps | Only the timestamp is affected; the count uses the monotonic clock. |
| The device of the entity is unreachable | The state sent is `UNAVAILABLE`, so nothing is counted. |
| The driver reports the same position twice while playing | The count runs from the first report; the error is at most the time between the reports. |

## Risks / Trade-offs

- [A driver that reports a stale position together with a state change to `PLAYING`] → The
  count starts from that report; the driver reported it as current.
- [The values in `entity_states` differ from what the driver reported] → Documented at
  `MediaPlayerUpdate::position`.

## Migration Plan

No API change. Verified with unit tests of the core with chosen times and an end-to-end
test.

## Open Questions

Whether a Remote uses `media_position_updated_at` when it is present, or the time of
receipt: not verified against a Remote. The design is right for both.
