# Proposal

## Why

At the start of a session a Remote subscribes to all its configured entities and then requests
`get_entity_states`. Since the library sends the state of each newly subscribed entity after the
subscription, a driver with about 55 entities sends 55 `entity_change` events and then the same
states again in the response. In a driver of the community (issue #18) this burst made the
Remote drop driver events and the connection, about 15 times in 5 seconds.

The state on subscribe was added because a Remote also requests the states before it subscribes
(6 of 14 sessions in the same logs): the response is then empty, and only the events bring the
states.

## What Changes

- A new subscription sends the state of the newly subscribed entities only once the Remote has
  requested `get_entity_states` in its session. Before that, the response brings them.
- A subscription to listed ids goes through those ids, not through all entities.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `entity-state`: "A new subscription delivers the current state" applies after the Remote read
  the entity states.

## Impact

- Integration API: no new messages; fewer `entity_change` events at the start of a session.
- No new crates, no public API change.
- A Remote that subscribes and never requests the entity states gets no state until an entity
  changes. Remotes request them at the start of every session.
