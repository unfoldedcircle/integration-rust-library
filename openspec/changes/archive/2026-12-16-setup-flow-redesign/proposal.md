# Proposal

## Why

The standard setup flow (`DeviceSetupFlow`) is built from a technical view, and it confuses users
and developers alike (#22, feedback from a real Remote, and the maintainer):

- **The search page shows an address field to every user.** Users read it as "I have to enter an
  address" and miss that leaving it empty searches the network. Most users don't know the IP
  address of their TV; a device that can't be discovered needs support either way.
- **The intro page carries input.** Since #130 the library adds a `setup_mode` dropdown (new or
  restore) to the page of `setup_data_schema`. The Remote shows that page at every setup and
  caches it until the driver version changes, so it should only inform.
- **Restoring a backup is an edge case,** yet it sits on the intro page of every setup, and the
  menu mixes backup and restore on one page that reads as backup only.
- **The SDK makes up an intro page** for a driver that registers a setup flow without
  `setup_data_schema`. The Integration API defines a driver without that page as a driver
  without setup; the SDK silently changes that rule instead of telling the developer.
- **Nobody can see which page comes from where:** the Remote, the library or the driver.

## What Changes

- **One normal path, discovery only:** intro page → an optional page of the driver with what the
  search needs → discovery → choose the device → pairing → settings. No address field, no restore.
  A search that finds nothing shows a help page that searches again.
- **An advanced setup for the rest,** chosen with one checkbox `uc.expert` on the intro page: enter an
  address, restore a backup, back up, the log level, and the driver's enhanced settings pages.
  It replaces `with_expert_options` and the `expert` checkboxes on the search page and the menu.
- **A pre-search hook** `DeviceSetup::search_form`: a page of the driver before discovery for
  what the search or lookup needs (an account, a region). It replaces `search_field`.
- **A later setup** shows the menu: configure, add, remove, reset and the driver's actions; the
  advanced setup adds backup, restore, the log level and the driver's actions marked
  `MenuAction::advanced()`. Backup (the text to copy) and restore
  (an empty field to paste into) are two actions.
- **No made-up intro page:** a setup flow without `setup_data_schema` is not used, and `bind`
  logs a warning; `package.sh` warns when `driver.json` has no `setup_data_schema`. `bind` also
  warns when the intro page of a standard flow has no `uc.expert` checkbox.
- **The setup guide gets a chapter with a diagram of every page,** who builds it, and when it
  shows: a first setup (normal, advanced, with a pre-search page), a later setup, and a driver
  without setup.
- **BREAKING (no release yet):** removed `with_expert_options`, `without_search_page`,
  `search_field`, `restore_field`, `SetupFlow::first_page_fields` and the default intro page; the
  action `backup_restore` becomes `backup` and `restore`. The intro page belongs in `driver.json`,
  as the Remote reads it from there at installation; `DriverMetadata::with_setup_form` stays for
  the examples and tests, which have no `driver.json`, and `DeviceSetupFlow::advanced_field` gives
  them the checkbox.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `device-setup`: the pages and paths of the standard flow.
- `driver-information`: no intro page of the library; a flow without one is not used.
- `driver-template`: `package.sh` warns about a `driver.json` without `setup_data_schema`.

## Impact

- `crates/ucr-integration/src/setup/devices/` (frame, runner, `DeviceSetup`, `DeviceSetupFlow`),
  `src/setup/mod.rs` (`SetupFlow`), `src/integration.rs`, `src/metadata.rs`, the 15 locales, the
  examples and their `driver.json`, the template, `tests/device_setup.rs`, the setup guide.
- Drivers on `main` that use the removed builder methods must move to the new hook and the
  checkbox; the guide's porting notes say how.
