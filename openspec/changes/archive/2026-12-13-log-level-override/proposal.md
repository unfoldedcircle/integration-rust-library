# Proposal

## Why

A user who reports a problem with a driver on the Remote is often asked for a debug log. The
Remote starts every driver with `UC_LOG_LEVEL` set, and the user cannot change it. The
library already offers a setup field for the log level (`LogHandle::level_field`), but the
level is lost when the driver starts again, and the standard setup flow does not offer it.

Changing the log level is a tool for finding errors, not a setting a user needs normally, so
it belongs with expert settings and not among the actions of the setup menu (plan of the
library, feature suggestion 4).

## What Changes

- The level from the code or from `UC_LOG_LEVEL` (or info) is the **default** level. A level
  the user chooses **overrides** it, also after the driver starts again, until the user sets
  it back. The override is kept in `log_level.json` in the configuration directory.
- `LogHandle::override_level(Option<Level>)`, `default_level`, `overridden_level`,
  `override_field` (a dropdown with "Default (<level>)" and the levels), and
  `logging::parse_override` with the value `logging::DEFAULT_LEVEL`.
- `DeviceSetupFlow::with_log_level(LogHandle)`: the menu of a reconfiguration gets a
  checkbox `expert`. Ticked, the setup shows the expert settings instead of the chosen action:
  the log level, to override the default or set it back.
- New texts of the library catalog in all its languages.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `logging`: the chosen level overrides the default level and is kept; a setup field for it.
- `device-setup`: the menu can offer expert settings with the log level.

## Impact

- Integration API: no new messages; the menu uses a `checkbox` field.
- No new crates.
- Behaviour change for drivers that call `init` and never override: none. A driver that
  wrote its own level file is not affected.
- Breaking: none; `LogHandle` gains methods. `setup::Field` gains no public API.
