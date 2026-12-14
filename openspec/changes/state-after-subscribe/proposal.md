# Proposal

## Why

An entity that a user adds in the web configurator shows *Unavailable* on the Remote, although
the driver has a state for it. The Remote core subscribes to the new entity and stores it only
after the driver's response; an `entity_change` that arrives before is dropped. The library sends
the state right after the response, so it always arrives too early, and the core does not ask for
the states afterwards. Drivers on the other libraries send their states later, after their own
handlers or a round trip to their device, and are not affected.

## What Changes

- After a subscription, the library sends the current state of each newly subscribed entity once
  more, 1 second later, if the Remote still subscribes to it and is not in standby.
- The state right after the response stays.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `entity-state`: the states of a subscription are sent once more after 1 second.

## Impact

- Integration API: `subscribe_events`, `entity_change`. No version dependency.
- One more `entity_change` per newly subscribed entity; none at the start of a session, where
  the Remote reads the states.
- No new dependencies. No change of the public API.
