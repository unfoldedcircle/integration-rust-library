# Design

## Context

Current State Analysis, measured at commit `cb342d7` (`main`), paths relative to
`crates/ucr-integration/`:

- `EntityRecord::position_at` (`src/engine/core.rs:335`) is the `tokio::time::Instant` at which
  the engine received a change of the state, position or time (`:511`, `:617`).
- `count_on` (`src/engine/position.rs:72`) adds the whole seconds of the monotonic clock since
  then (`:87`), at most the duration, and sends the time of the send as
  `media_position_updated_at` (`:98`).
- `keep_pair` (`src/engine/position.rs:50`) sends the position and its time together.
- `set_now` (`src/engine/core.rs:458`) says the core reads no clock, but `Core::new` does.

How the Remote shows the position (its current UI): while the state is playing, the reported
`media_position` plus the whole seconds since `media_position_updated_at`, or since it received
the position when the time did not change; at most the duration if there is one, and a time in
the future does not move it back. A new position or a new time is a report; a start or stop
without one continues from the position it shows.

## Goals / Non-Goals

**Goals:** the position the library sends later is the one the Remote would show at that
moment; it survives a suspend of the system.

**Non-Goals:** sending a position in a live `entity_change` that the driver did not report;
adding a time to positions that come without one.

## Decisions

### A mark: when the position was right, by the wall clock

`Mark { at: SystemTime, taken: Now }`. The seconds since the mark are the wall-clock time since
`taken` plus `taken.wall - at`. If the wall clock is behind `taken.wall`, the monotonic time
since `taken` is used instead. The wall clock runs while the system is suspended; it is also
what the Remote compares `media_position_updated_at` with.

### The reported time, if it came with the change

A change of `media_position` or `media_position_updated_at` sets the mark. Its time is the
`media_position_updated_at` of that change, if it can be read as RFC 3339, otherwise now. A
time that did not change belongs to an older position (a driver that reports a seek without a
new time), as the Remote also takes it. A small reader of RFC 3339 instead of a date crate: the
library writes the format itself and needs only to read it back.

Rejected: adding the time of now to every position without one. A driver that sends all
attributes with each update, the position unchanged, would restart the count with every change
of the volume, and the Remote would jump back.

### A change of the state continues

A change of the state without a position or time takes a new mark at now. If the media played,
the kept position becomes the counted one first; the kept time becomes now. The kept attributes
change, but nothing is sent: the Remote continues by itself. Before, the count restarted from
the old position, which lost the time the media played.

### The time of a counted position

A counted position grows by whole seconds, so it is sent with `at` plus those seconds: the
start of the media, time minus position, stays where it was.

### Not changed

- Live media without a duration is counted on: the Remote counts it as well.
- A position above the duration is lowered to the duration: the Remote does the same.
- No time is added to a position without one (see above): a new item at the same position needs
  a new time, which the docs say.

## Risks / Trade-offs

- A wall clock that jumps forward (a first time sync) makes the count jump; the Remote's count
  jumps in the same way.
- A device clock that differs from the Remote's moves the count by that difference, as on the
  Remote.

## Failure Mode Analysis

| Failure | Effect | Handling |
|---|---|---|
| Time cannot be read | no reported time | count from now |
| Time in the future | negative span | no count until then |
| Wall clock went back | span negative | monotonic span since the mark |
| System suspended | monotonic clock stood still | the wall clock counts |

## Verification

Unit tests with set clocks: the count by the wall clock while suspended and after the clock went
back; from the reported time; a state change while playing and to playing; whole-second times;
the RFC 3339 reader. `tests/media.rs` end to end.
