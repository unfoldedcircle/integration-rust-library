# Proposal

## Why

Feedback in #22 (15 Dec): the settings pages of a configured device and an own menu action work
on a copy of the device, and the flow stores that copy at the end. What the running driver
stored for the device meanwhile is overwritten, such as a new address after a DHCP change or
settings it found in a long check of the device.

## What Changes

- A provided method `DeviceSetup::merge(&self, stored, edited) -> Device`, by default `edited`.
  When the flow stores a device in place of a stored one after the settings pages or an own
  action, it calls `merge` with the device as it is stored at that moment, in the same change of
  the store.
- Not for a paired, restored or new device: there the setup's device is the new state.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `device-setup`: what the driver stored during a setup is kept as far as `merge` keeps it.

## Impact

- API: one provided trait method; existing drivers keep today's behaviour.
