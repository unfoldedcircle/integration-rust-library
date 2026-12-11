# Proposal

## Why

Most drivers manage a list of devices, and their setup flows are the same conversation: on
the first setup find a device, in the network or by its address, pair it and store it; on a
later setup show a menu to add, change or remove a device or to start over. The setup flows
of four existing drivers (Apple TV, Denon AVR, Android TV, Philips Hue) were compared for
this change: they share the states, the menu with its field ids `choice` and `action`, the
address that may stay empty, the choice among found devices and the handling of a device
that is configured already. They differ only in how a device is found and paired.

With the library a driver still writes all of it, and its setup flow has no way to tell the
running driver about a new device.

## What Changes

- `ucr_integration::config`: `DeviceStore`, the list of configured devices in a file, and
  `DeviceStore::changes`, which tells the running driver which devices were added, changed
  and removed, starting with the devices that are stored. `DeviceConfig` is the trait of a
  stored device: an id and a name.
- `ucr_integration::setup`: `DeviceSetup`, the part a driver writes (`discover`, `pair`,
  optionally `reconfigure`), and `DeviceSetupFlow`, the setup flow made from it, with the
  menu, the address page, the choice among found devices and the check for devices that are
  configured already. Its texts come from the catalog of translations of the library
  (change `translation-catalogs`), and a driver can change single ones.
- `SetupContext::aborted`: resolves when the setup was aborted, for a flow that waits on
  something other than a question (issue #22). The scaffold uses it, and stores nothing for
  a setup that was aborted.
- Example `devices`.

Not in this change: backup and restore of the configuration in the setup (none of the four
flows has it, and a page that shows the configuration needs a field that is kept out of the
message trace first, issue #22); migrating stored devices of an older version; waiting for a
running flow before a new setup starts and a setup timeout (issue #22).

## Capabilities

### New Capabilities

- `device-setup`: the stored list of devices of a driver and the standard setup flow that
  manages it.

### Modified Capabilities

- `driver-setup`: a flow can wait for the abort of its setup.

## Impact

- Integration API: no new messages; the scaffold uses the setup messages as any flow.
- No new crates.
- Additive.
