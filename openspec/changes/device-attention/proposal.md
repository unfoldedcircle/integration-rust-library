# Proposal

## Why

#166: a driver knows when a configured device needs the user, such as a TV that rejected the
driver's pairing and has to be paired again. The device page of the standard setup flow lists
every configured device as `name (id)`, and the driver can add nothing to it. The user cannot see
which device to choose for an own action such as "pair again", and notices the problem only as an
unavailable entity. The Python Android TV driver marks such a TV with `!` in its list.

## What Changes

- `DeviceSetup::attention(&self, device) -> Option<Text>`: the reason a configured device needs
  the user, `None` by default.
- The device page lists a marked device as `! <name> (<id>): <reason>`, in each language of the
  reason, and preselects the first marked device for an own action for a device.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `device-setup`: a configured device that needs the user is marked.

## Impact

- API: additive, a provided method of `DeviceSetup`.
- Code: `setup/devices/mod.rs`, `setup/devices/runner.rs`, `text.rs`; `tests/device_setup.rs`.
- Docs: the setup chapters of the book (standard flow, reference, examples), CHANGELOG.
