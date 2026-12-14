# Design

## Context

Current State Analysis, measured at commit `7a8c3c9` (`main`), paths relative to
`crates/ucr-integration/`:

- A session starts as connected (`src/engine/core.rs:303`), so a subscription wakes the devices
  of its entities. Each `connect` clears the devices the session uses (`src/engine/core.rs:1646`),
  so the next look wakes them again.
- `position::stamp` adds a time only when the position differs from the kept one
  (`src/engine/position.rs:33`).

## Goals / Non-Goals

**Goals:** one wake at the start of a session; a resumed player counts from the resume.

**Non-Goals:**
- Counting the kept position on after a wake: the library sends the values as reported.
- Spreading the events of one subscription: the Remote's event queue is fixed in its firmware.

## Decisions

### The first `connect` of a session

A flag in the session marks that the Remote sent `connect`. Only a later `connect` clears the
devices in use. After `disconnect`, the devices are out of use already, so the `connect` that
follows wakes them as before.

### A new state restarts the count

A position without a time gets the time of receipt when the update has a `state` that differs
from the kept one. A volume change or the same state at the same position gets no new time.

## Verification

- Unit test: `subscribe_events`, then `connect`, gives one wake; a second `connect` gives one
  more. The test fails on the old code.
- Unit test: `PLAYING` at the kept position after `PAUSED` gets the time of now; the same state
  at the same position does not. The test fails on the old code.
