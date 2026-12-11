# Proposal

## Why

The `device_state` of the Integration API is the state of the integration driver. The
library derived it from the connections of the driver's devices: with every device
disconnected the driver reported `DISCONNECTED`, and one unreachable device with no other
connected turned it to `ERROR`. That mapping is wrong, as the architect of the Integration
API confirmed in the review of the connection supervisor: a Remote can stop talking to a
driver that reports `ERROR` or `DISCONNECTED`, and the state has no meaning per device when
a driver manages several. The first developer who moved drivers to the library reported the
effect (issue #20); both of his drivers report `CONNECTED` while they run.

## What Changes

- **BREAKING** (unreleased behaviour): the connection of a device no longer changes the
  device state of the driver. It only decides what Remotes see of the entities of that
  device, as before.
- **BREAKING**: the device state of a driver is `CONNECTED` from its start, until the driver
  sets another one with `IntegrationHandle::set_device_state`. It was `DISCONNECTED`.
- The documentation of `set_device_state` said that a state stays until it is set, which
  the code did not do; now it does.
- The connection supervisor reports `Connecting` when it starts an attempt. It left that
  out, because `Connecting` also changed the device state of the driver. The library can
  then act on every phase of a connection.

Not changed: `Connecting` and `Unreachable` show the entities of a device as unavailable.
An entity must not look usable while its device is still connecting.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `device-lifecycle`: a device connection does not change the device state of the driver.
- `driver-information`: the device state is connected until the driver sets it.
- `connection-supervisor`: the supervisor reports every phase of a connection.

## Impact

- Integration API: a driver sends `device_state` only when it sets a state itself, and
  answers `connect` and `get_device_state` with `CONNECTED` by default.
- No new crates. A driver that relied on the derived state sets its state itself.
- The entities of a supervised device are unavailable while it connects, also at each wake
  of a Remote: they show what is the case.
