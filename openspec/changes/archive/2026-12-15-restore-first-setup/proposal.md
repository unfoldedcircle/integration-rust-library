# Proposal

## Why

A backup of the standard setup flow can only be restored from the menu of a later setup. A user
who removed the integration for a while, for example because of the limit of custom
integrations, has to set up every device again (#22). The Python driver framework offers a
restore at the first setup, so many users know that flow.

## What Changes

- The first page of the library, which a driver without a first page of its own gets, has the
  dropdown `setup_mode` of `DeviceSetupFlow`: `new` (selected) and `restore`.
- With `restore`, a first setup shows the backup page empty, with its own title and note. The
  pasted list becomes the devices, as a restore in the menu does; there is no search and no
  pairing.
- `DeviceSetupFlow::restore_field()` gives the field to a driver with a first page of its own.
- `SetupFlow::first_page_fields()`, a provided method that returns no field by default, lets a
  flow add fields to the first page of the library.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `device-setup`: a backup can be restored at a first setup.

## Impact

- Provided trait method: no change for existing flows.
- New catalog keys `setup.devices.first.*` and `setup.devices.restore.*` in 15 languages.
