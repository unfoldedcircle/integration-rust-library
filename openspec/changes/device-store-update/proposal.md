# Proposal

## Why

Four points of issue #24 about the stores that keep a driver's devices and settings:

- **A running driver could overwrite a setup's change.** To change one field of a stored device,
  such as an address it learned, a driver read the device and wrote it back. If a setup stored
  new credentials for the same device in between, the old credentials were written back.
- **A change did not say what changed.** `DeviceChange::Updated` had only the new device. A driver
  could not tell a new name from a new address, and its own write came back to it as a change,
  which made the example reconnect for nothing.
- **A duplicate device was dropped silently**, when the list was loaded and in `replace`.
- **A failed write gave no reason.** A value that cannot be written as JSON failed with
  "invalid configuration" and nothing else.

## What Changes

- `DeviceStore::update(id, change)` changes one device under the store's write lock.
- `DeviceChange::Updated { old, new }`. The example `devices` reconnects only when the address
  changed.
- A second device with the same id is left out with a warning.
- `ConfigError::Unwritable { path, reason }` for a value that cannot be written as JSON.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `device-setup`: changes carry the old values; a device can be changed in place; duplicates are
  reported.
- `config-store`: a write error says why.

## Impact

- Public API: `DeviceStore::update`, `ConfigError::Unwritable` (the enum is `#[non_exhaustive]`),
  and `DeviceChange::Updated` becomes a struct variant. Nothing is released, so no driver breaks.
- No new crates.
