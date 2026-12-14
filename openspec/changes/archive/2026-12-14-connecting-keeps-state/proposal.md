# Proposal

## Why

Two lamps of the example `devices`, added in the web configurator, ended one *Off* and one
*Unavailable*. The driver trace shows why the library is the odd one out: for each entity a
subscription sent `OFF`, then `UNAVAILABLE`, then `OFF` within 1 ms. The subscription makes the
device wanted, the supervisor reports it as connecting, which made its entities unavailable, and
connects at once. The drivers of the other libraries send one state per entity, and the Remote
core handles that reliably; it does not keep the last state of such a burst every time.

## What Changes

- Connecting no longer makes the entities of a device unavailable by itself: it keeps what
  Remotes saw. After an unreachable device the entities stay unavailable until it is connected
  or disconnected; after a connected or disconnected device they keep their states.
- An unreachable device still makes its entities unavailable, so a failed attempt of the
  supervisor shows them as unavailable.
- ADR 0010 is changed in place (allowed before the first release), as are the rustdoc of
  `DeviceConnection` and `DeviceHandle` and `docs/porting.md`.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `device-lifecycle`: when the entities of a device are unavailable.

## Impact

- Integration API: `entity_change`, `entity_states`. No version dependency.
- A subscription or a wake-up of a Remote sends one `entity_change` per entity instead of three.
- No new dependencies. No change of the public API's signatures.
