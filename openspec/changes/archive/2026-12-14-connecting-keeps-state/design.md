# Design

## Context

Current State Analysis at commit `2af591e` (`main`), paths relative to `crates/ucr-integration/`:

- `DeviceConnection::hides_entities` (`src/device.rs`) was true for `Connecting` and
  `Unreachable`; `effective`, `publish` and `set_connection` (`src/engine/core.rs`) used it.
- `Supervisor` reports `Connecting` before every attempt, and a subscription makes a device
  wanted, so a supervised device that connects at once sent `UNAVAILABLE` and its state again
  within a millisecond (driver trace of the example `devices` on a Remote).

## Goals / Non-Goals

**Goals:** one state per entity when a Remote subscribes or wakes up; unavailable entities for a
device that cannot be reached.

**Non-Goals:** timers or delays; changes of the Remote core.

## Decisions

- **Connecting keeps the visibility it follows.** The device record keeps `hidden`:
  `Unreachable` sets it, `Connected` and `Disconnected` clear it, `Connecting` keeps it.
  Alternatives: hide only after a connect takes longer than some time (a timer, rejected); never
  hide while connecting, also after unreachable (the entities would flash their old state
  between two failed attempts).
- **A first attempt that fails shows the entities as unavailable** through `Unreachable`, which
  the supervisor reports for a failed attempt.

## Risks / Trade-offs

- [A device that takes long to connect shows the old states meanwhile] → as with the drivers of
  the other libraries; a failed attempt makes them unavailable.
- [Drivers that relied on `Connecting` alone to hide entities] → none is released; the rustdoc
  and the porting guide say so.

## Migration Plan

Verification: engine unit tests (connecting keeps the states, after unreachable it keeps them
unavailable), the supervisor end-to-end tests, all feature sets; a manual run of the example
`devices` with two lamps on a Remote and its web configurator.
