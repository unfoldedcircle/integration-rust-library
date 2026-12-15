# Design

## Context

Current State Analysis at commit `2e39739` (`main`), paths relative to `crates/ucr-integration/`:

- `src/engine/core.rs` `set_connection` sends the state of each entity of a device whose
  visibility changes, `UNKNOWN` for an entity without a state.
- `end_standby` and the `subscribe_events` handler send `effective` attributes, which have no
  state for such an entity; the subscription skips an entity without attributes.

## Goals / Non-Goals

**Goals:** a Remote never keeps `UNAVAILABLE` for an entity whose device is back.

**Non-Goals:** a state for an entity without one in `get_entity_states` (the response replaces
what the Remote knows, so it is not stale).

## Decisions

- **`UNKNOWN` for a missing state where the engine sends the whole state as a change** (option A,
  maintainer decision). Alternative B: keep the subscription silent and assume that a Remote
  forgets an entity it unsubscribed from; not verified.

## Risks / Trade-offs

- [One more event per subscription to an entity without a state] → rare: entities usually start
  with attributes.
