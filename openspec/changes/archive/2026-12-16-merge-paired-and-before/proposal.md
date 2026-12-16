# Proposal

## Why

Feedback in #22 (16 Dec) on `DeviceSetup::merge` (#147):

1. A device paired in place of a configured one with the same id, as in a reset, replaces it
   without `merge`. What the running driver stored for it while the pages were open is lost,
   and the driver cannot avoid it.
2. `merge` gets the stored and the edited device, but not the copy the setup started from. When
   both differ in a value, the driver cannot tell whether the user or the driver changed it.

## What Changes

- `merge` is also called for a paired device that takes the place of a stored device with its
  id, in a first setup, a reset or an add.
- **BREAKING** (on `main` only; no release has `merge`): `merge(&self, before, stored, edited)`
  also gets `before: Option<&Device>`, the device as it was stored when the setup took its copy.
- A restored device is still stored without `merge`: the backup is what the user wants.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `device-setup`: `merge` also for a device paired again, with the device before the setup.

## Impact

- API: one more argument of a provided trait method; drivers with the default see no change.
