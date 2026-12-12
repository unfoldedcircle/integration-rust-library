# Design

## Context

Current State Analysis, measured at commit `8b33001` (`fix/outbound-bursts`), paths relative to
`crates/ucr-integration/src/`:

- `Session::standby` is set by `enter_standby` and cleared only by `exit_standby`
  (`engine/core.rs`, `fn event`), which also sends the device state, the missed entity
  definitions and the missed changes. `connect` sends the device state unless the Remote is in
  standby. A request does not look at standby.
- `subscribe_events` updates the subscriptions and answers 200 (`fn request`,
  `R2Request::SubscribeEvents`). An entity added after the subscription is sent at once
  (`fn add_entity`).
- `get_entity_states` lists every subscribed entity; `send_change` sends to every subscribed
  Remote. Only `get_available_entities` filters by `Session::supports`.
- An update sends the changed attributes; `position::keep_pair` adds the position or its update
  time of a media player (`Input::UpdateEntity`). Nothing does the same for a sensor.

## Goals / Non-Goals

**Goals:** the four points above.

**Non-Goals:** sending the device state after authentication (18-3); deferring
`get_entity_states` while a device connects (18-7); a stream of session events (18-5).

## Decisions

- **One function ends standby.** `exit_standby` calls it always; `connect` and a request of an
  authenticated Remote call it when the Remote is in standby. Its messages go before the
  response to the request. A wake followed by `get_entity_states` can send a state twice; the
  API allows both, and it already happens today after `exit_standby`.
  A Remote should not send requests in standby; this is a safety net for a missing
  `exit_standby`, as in the existing drivers. Ending standby this way is logged as a warning, so
  that how often it happens can be watched.
- **A subscription sends what it adds.** The driver compares the subscriptions before and after
  the request and sends one `entity_change` per existing, supported entity that became
  subscribed. Alternative: send the state of every subscribed entity on every request. Rejected:
  a Remote that subscribes again would get everything again.
- **Unsupported types are filtered where states go out:** `get_entity_states`, `send_change`
  and the new subscription states, with `Session::supports`, as `get_available_entities` does.
- **A sensor's unit takes its value along.** The rule sits next to `position::keep_pair`, as
  one small function in the core.

## Failure-Mode Analysis

| Failure | Behaviour |
|---|---|
| A Remote subscribes to all entities of a large driver | One message per entity in one step; one queue item since `outbound-bursts`. |
| A Remote sends a request while it goes to standby | Unverified whether firmware does that; the standby would end, and events flow until the next `enter_standby`. |
| A Remote wakes and asks for the states | It may receive a state twice. |
| A Remote has not reported its types yet | It is treated as supporting every type, as before. |

## Risks / Trade-offs

- [A Remote that sends requests during standby gets events it does not need] → The firmware
  sends `exit_standby` on wake; ending standby on a request is the safety net other drivers
  have, and costs at most the battery of one wake.

## Migration Plan

None.

## Open Questions

None.
