# Proposal

## Why

#167: the restore page of the standard setup flow checks a pasted backup for its JSON form, empty
ids, ids given twice and, for a single-device driver, more than one device. A backup that passes
replaces the configured devices. A driver cannot refuse a backup whose devices are well-formed but
cannot be used: a stored credential that does not load, a certificate with a key that does not
belong to it, a value outside its range. It finds out only after the working configuration was
replaced, when the page that could have said so is closed.

## What Changes

- `DeviceSetup::check_restore(&self, devices)`: optional and async, called after the library's
  checks and before the devices are replaced, only for a backup that differs from the configured
  devices. An `InvalidInput` error shows the restore page again with its message and the pasted
  text, and nothing is replaced; another error ends the setup. Default: every backup is accepted.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `device-setup`: the driver can refuse a backup.

## Impact

- API: additive, a provided method of `DeviceSetup`.
- Code: `setup/devices/mod.rs`, `setup/devices/runner.rs`; `tests/device_setup.rs`.
- Docs: the setup reference of the book, CHANGELOG.
