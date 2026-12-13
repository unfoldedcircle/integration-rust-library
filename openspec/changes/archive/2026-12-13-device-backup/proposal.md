# Proposal

## Why

A user who reinstalls a driver, moves to another Remote or breaks the configuration of a
driver has to set up every device again, pairing included. Drivers of the community offer a
backup in their setup: the Kodi driver shows its configuration as text to copy, and takes a
text that is pasted back. The standard setup flow of the library has no such step, so a
driver that uses it cannot offer one (plan of the library, feature suggestion 1).

## What Changes

- The menu of a reconfiguration in `DeviceSetupFlow` gets the action `backup_restore`. It
  shows a page with the configured devices as JSON text in a field `config`, the same field
  ids as the Kodi driver. The user copies the text to keep a backup; to restore, the user
  replaces it with a backup and confirms. The devices of the backup then replace all
  configured devices, and the running driver is told through `DeviceStore::changes`.
- A text that is not a list of devices of the driver, or that has an id twice, is refused on
  the same page with the text the user entered, and nothing is stored.
- `DeviceStore::replace`: replaces all devices at once, for drivers with their own flows too.
- New texts of the library catalog in all its languages.

Not in this change: a restore in the first setup (see design); a backup of other values
than the device list; an encrypted or signed backup.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `device-setup`: the menu offers a backup and restore of the configured devices.

## Impact

- Integration API: no new messages. The page uses a `textarea` field, which every Remote with
  the setup flow of API 0.19 shows. Message tracing already hides the values of `textarea`
  fields and of `input_values`, so the configuration with its credentials is not logged.
- No new crates.
- Additive. A driver whose devices hold secrets shows them in the page; that is what a
  backup is for, and the page is only seen by who runs the setup.
