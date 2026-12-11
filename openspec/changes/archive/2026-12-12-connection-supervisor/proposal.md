# Proposal

## Why

A driver connects to a device while a Remote uses it and has to reconnect when the
connection is lost. Every driver writes that loop itself, on top of `DeviceHandle::wanted`,
and the first developer who moved two drivers to the library reported what the loop needs and
does not get (issues #18 and #20):

- A Remote that wakes up while the device is already wanted, or a quick change of the signal
  to false and back, gives no signal. Drivers reconnect at once and start their backoff over
  when a Remote wakes up.
- Reporting `Connecting` for each reconnect shows the entities as unavailable for a moment at
  each wake.

## What Changes

- `Wanted::woken`: waits until a Remote starts to use the device. It also fires while the
  device is wanted already.
- New module `ucr_integration::supervisor`. `Supervisor` runs the connect function of the
  driver while the device is wanted, reports the connection of the device and tries again
  with a growing delay when the device cannot be reached. A wake or `SupervisorHandle::retry`
  tries again at once. Credentials that the device refuses end the attempts until a wake or
  `retry`.
- The connect function gets a `Link`: it reports that the connection is up, and learns when
  to close it and when a Remote woke up.
- Example `supervisor`.

Not in this change, kept for the work on the reported issues: what `Connecting` does to the
entities, the device state of the driver that is derived from the devices, a delayed answer to
`get_entity_states`, events about Remote sessions. The `device` example and the rustdoc of
`DeviceHandle` are not changed.

## Capabilities

### New Capabilities

- `connection-supervisor`: keeping a device connected while a Remote uses it.

### Modified Capabilities

- `device-lifecycle`: a device also tells when a Remote starts to use it.

## Impact

- Integration API: no messages.
- No new crates. The jitter of the delay comes from the standard library.
- Additive. `Wanted::changed` now waits for a change of the value itself, see `design.md`.
