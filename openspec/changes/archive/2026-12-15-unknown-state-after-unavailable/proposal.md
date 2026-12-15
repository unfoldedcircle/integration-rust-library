# Proposal

## Why

A new property test of the engine with entities and a device found two paths in which a Remote
keeps showing an entity as unavailable after its device is back. Both concern an entity that has
no state yet (added without initial attributes) whose device was unreachable: the Remote got
`UNAVAILABLE`, and the change back to `UNKNOWN` reaches only a Remote that is awake and
subscribed at that moment.

- A Remote in standby gets the kept attributes when it wakes up: none, so nothing changes.
- A Remote that unsubscribed and subscribes again gets no state for an entity without
  attributes.

## What Changes

- The `entity_change` after a standby and after a new subscription carries `state: UNKNOWN` for
  an entity without a state, as the change of a device connection does. A new subscription to
  such an entity now sends that event; before, it sent none.
- A property test with two Remotes, a device with two entities and an entity on its own checks
  after random steps that each awake Remote knows the current attributes, gets changes only of
  subscribed entities and not in standby, gets one answer per request, and that the device is
  wanted while a Remote uses it.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `entity-state`: the state after a standby and of a new subscription.

## Impact

- One more `entity_change` when a Remote subscribes to an entity without a state.
