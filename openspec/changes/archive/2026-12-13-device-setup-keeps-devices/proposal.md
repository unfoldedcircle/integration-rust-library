# Proposal

## Why

A review of the standard setup flow by a driver author (issue #22) found that it can lose or
mix up configured devices:

- A first setup and the action `reset` empty the list before the first page. When the user
  then aborts or the pairing fails, every device and its credentials are gone, and the
  running driver removes them all. This contradicts the rustdoc: "Nothing is stored for a
  setup that is aborted".
- In add mode, a device that the driver pairs with the id of another configured device
  silently replaces it.
- `reconfigure` returning another id keeps the chosen device and replaces the device with the
  new id instead.
- A store whose caller is dropped while the file is written (the flow 5 s after an abort)
  writes the file but does not update the list in memory; the next change writes from the
  old list.

## What Changes

- A first setup and `reset` keep the list until a device is paired, then replace it in one
  write (`DeviceStore::replace`).
- A device that `pair` or `reconfigure` returns with the id of another configured device is
  refused as already configured.
- A device `reconfigure` returns takes the place of the chosen one, also with another id, in
  one write.
- `DeviceStore`: a change runs its write and the update of the list in a task of its own, so
  a write that has started always completes.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `device-setup`: the stored devices survive an aborted or failed first setup and reset;
  pairing or changing into a configured id is refused; a changed id replaces the chosen device;
  a started write completes.

## Impact

- Behaviour change of `DeviceSetupFlow` only where it lost or mixed up devices. A running
  driver sees the removal of the old devices after the pairing instead of at the start.
- No public API change; no new crates.
