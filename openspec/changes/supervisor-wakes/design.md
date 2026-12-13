# Design

## Context

Current State Analysis, measured at commit `cb342d7` (`main`), paths relative to
`crates/ucr-integration/`:

- `refresh_wanted` (`src/engine/core.rs:1182-1207`) pushes `Effect::Wanted` when the value
  changes and `Effect::Woken` when a session starts to use the device; it clones the id for
  `session.using.insert` on every call (`:1192`). It runs after every input but the two most
  frequent ones (`:703`).
- The engine loop applies the two effects with two `send_modify` calls
  (`src/engine/mod.rs:380-392`).
- The `connect` event sets `connected` (`src/engine/core.rs:1563-1572`); a Remote that is
  connected already keeps its `using` set, so nothing wakes.
- The supervisor takes the wakes as seen at the top of its loop (`src/supervisor.rs:202`) and
  resets the failures only when a wake ends its wait (`:277-284`).
- `Wanted::catch_up` (`src/device.rs:281`) is crate-private.

## Goals / Non-Goals

**Goals:** the delays start over at every wake; a reader never sees the value without its wake;
a `connect` makes the supervisor try at once.

**Non-Goals:** interrupting an attempt that runs (the connect function can wait on
`Link::woken`); a reason or attempt count in `Link`; a signal when a Remote goes to standby.

## Decisions

### One effect

`Effect::Use { device, wanted: Option<bool>, woken: bool }`, applied with one `send_modify`.
Two receivers of the same channel see either both changes or neither.

### `connect` clears what the Remote uses

The `connect` event clears the session's `using` set, so `refresh_wanted` finds every device
the Remote uses as newly used and wakes it. The value does not change. In standby the set is
empty already, so nothing changes there.

### Delays from the start of the attempt, and a least gap

The delay is the time between the starts of two attempts when the first never connected: a
connect that timed out has waited already. After a connection that was up, it counts from its
end, so a connection that drops after a moment still backs off. Whatever ended the wait (the
delay, a wake or `retry`), the next attempt starts no sooner than 50 ms (`MIN_GAP`) after the
last one ended, and `backoff` raises a smaller initial delay to 50 ms. 50 ms allows fast
retries after a wake (at most 20 attempts a second) without a busy loop.

### The wake at the loop top

`Wanted::catch_up` returns whether the wakes moved since the last look. The supervisor resets
its failures then, so the wake that ends a wait for a Remote counts like one that ends a delay.
A wake during an attempt was already counted: the wait after a failed attempt returns at once.

## Risks / Trade-offs

- A Remote that sends `connect` often makes the connect function read the state of the device
  each time. The Remote sends it at the start of a session.

## Failure Mode Analysis

| Failure | Effect | Handling |
|---|---|---|
| Reader on another thread | sees value and wake together | one `send_modify` |
| `connect` in standby | ends the standby, wakes | as before |
| `connect` while used | wake, value unchanged | supervisor tries at once if it waits |
| Wake while no Remote used the device | delays start over | `catch_up` result |

## Verification

- Unit tests: one `Use` effect with value and wake; a `connect` while used is a wake.
- `tests/supervisor.rs`: a wake after the delay ended while the Remote slept starts the delays
  over (fails without the change: 1.5 s instead of 100 ms); with no delay, attempts are 50 ms
  apart (before: 1.4 ms); a slow attempt is followed after the least gap, not the full delay
  (before: 176 ms after a 300 ms attempt with a 200 ms delay).
