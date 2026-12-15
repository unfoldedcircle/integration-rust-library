# Proposal

## Why

The duplicate check of the standard setup flow compares one stored id. An Apple TV has several
ids, and the stored one can change with a tvOS update. Discovery then finds the same device with
another id, the check misses it, and the user adds it a second time (#22).

## What Changes

- `DeviceConfig::matches(&self, id) -> bool`, by default `self.id() == id`. A device with several
  ids returns `true` for each.
- `DeviceStore::matching(id)` returns the configured device that matches.
- When a device is added, the standard flow leaves out found devices that match a configured
  device, and refuses a paired device that matches one, with `ALREADY_CONFIGURED` and a message
  that names the configured device, in every language of the library's catalog.
- Configuring a device and the id checks of the store keep comparing `id()`.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `device-setup`: a device is not added twice.

## Impact

- A new provided trait method: no change for existing drivers.
- A new catalog key `setup.devices.error.configured_as`.
