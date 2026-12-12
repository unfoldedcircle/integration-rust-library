# Proposal

## Why

Four points from issues #18 and #19, all about what a Remote receives:

- Only `exit_standby` ends the standby of a Remote. A Remote that wakes and sends a request or
  `connect` without `exit_standby` never receives an event again on that connection. Other
  drivers, among them the public Home Assistant driver, take any request as the end of standby.
- `subscribe_events` sends nothing. A Remote that subscribes to an entity that exists, for
  example after the user configured one more entity, shows no state until the entity changes or
  the Remote asks for the states. The library already sends the state when the entity is added
  after the subscription; the other order is missing. Python drivers push the state in their
  subscribe handler.
- The entity states and `entity_change` events include entity types the Remote did not report
  as supported. The library's own requirement says to leave them out; only the available
  entities do.
- An update of only the unit of a sensor sends the unit alone. The entity documentation says
  that sending only the unit is not valid.

## What Changes

- The standby of a Remote ends with `exit_standby`, `connect` or any request. What it missed is
  sent then, as for `exit_standby`.
- After answering `subscribe_events`, the driver sends `entity_change` with all kept attributes
  for each existing entity that was not subscribed before. A Remote in standby gets them when
  the standby ends.
- Entity states and `entity_change` events leave out types the Remote does not support.
- A changed sensor unit is sent with the kept value.

This change depends on `outbound-bursts`: a subscription to all entities sends one message per
entity in one step.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `entity-state`: standby ends on any request or `connect`; a new subscription sends the
  current state; a sensor's unit goes with its value.
- `entity-registry`: entity states and changes leave out unsupported types.

## Impact

- Code: `engine/core.rs`.
- No public API change, no new crates. On the wire: more `entity_change` events after
  `subscribe_events` and after a request that ends standby.
