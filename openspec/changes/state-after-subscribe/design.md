# Design

## Context

Current State Analysis at commit `199aae0` (`main`), paths relative to `crates/ucr-integration/`:

- `src/engine/core.rs`, `subscribe_events`: after the response, the states of newly subscribed
  entities are sent, once the Remote has read the states in its session (`read_states`).
- The Remote core, when an entity is configured, sends `subscribe_events`, waits for the
  response, and only then stores the entity; changes of an entity it cannot load are dropped. It
  asks for the states only after a connect or a `device_state` `CONNECTED`.
- Reproduced with the example `devices` and the Remote simulator: the state is sent within
  milliseconds of the response.

## Goals / Non-Goals

**Goals:** a newly configured entity shows its state on a Remote, without driver code.

**Non-Goals:** changing the Remote core.

## Decisions

- **Send once more after 1 second**, with the state of that moment. Storing an entity takes the
  core a few milliseconds; 1 second is far beyond, and soon enough for the user who just added
  the entity. Alternatives:
  - only a delayed send: the state right after the response is right for Remotes that store
    first, and tests rely on it;
  - sending `device_state` to make the core read the states: a misuse of the device state, and
    still a race;
  - waiting for a sign that the Remote stored the entity: the Remote sends none.
- **A timer effect as for authentication** (`Effect::RepeatStates`, `Input::RepeatStates`):
  the engine stays sans-IO; the timer task ends with the engine.
- **Only entities whose state was sent:** the start of a session, where the Remote reads the
  states, gets no repeat.

## Risks / Trade-offs

- [One extra message per newly subscribed entity] → only for subscriptions after the session
  start, which follow a user's configuration.
- [A Remote that disconnects within the second] → the repeat finds no session and sends nothing;
  connection ids are not reused.
- [The bound: 1 second] → a Remote that stores later still misses it; none is known.

## Migration Plan

Verification: unit test of the engine (timer, current state, unsubscribed, standby, gone), the
end-to-end test `subscribing_sends_the_current_state` with the Remote simulator, all feature
sets; a manual run of the example `devices` with a Remote and its web configurator.
