# Design

## Context

Current State Analysis, measured at commit `8bceb56` (`feat/device-backup`, PR #77), paths
relative to `crates/ucr-integration/`, lines as on `main` before this change:

- `logging::init` takes the level from `UC_LOG_LEVEL`, or else info; `init_with_level`
  takes it from the code (`src/logging.rs`).
- `LogHandle` (`src/logging.rs:111`) wraps the reload handle of the level filter:
  `set_level`, `level`, `level_field` (a dropdown with the current level selected). Nothing
  is kept; after a restart the driver has the level of the start again.
- On the Remote, every driver runs with `UC_LOG_LEVEL` set, and a user cannot change it.
- `DeviceSetupFlow` (`src/setup/devices.rs`) has no settings besides the devices.
- The Integration API has no notion of expert settings; a setup page has checkbox fields.

## Goals / Non-Goals

**Goals:** a user can raise the log level of a driver on the Remote for a while, also across
restarts, and set it back; the option is out of the way of normal setups.

**Non-Goals:** per-module levels; a level per Remote; other expert settings now (the page is
the place for them later).

## Decisions

### The environment is the default, the user's choice overrides it

The Remote always sets `UC_LOG_LEVEL`, so a choice that loses against it would never work.
The level from code or environment is the **default**; an **override** the user chose wins
until the user sets it back. "Default" is an item of the field, so going back is explicit
and does not need a second action.

```rust
impl LogHandle {
    pub fn default_level(&self) -> Level;
    pub fn overridden_level(&self) -> Option<Level>;
    /// `None` sets the default level again and removes the kept override.
    pub async fn override_level(&self, level: Option<Level>) -> Result<(), ConfigError>;
    pub fn override_field(&self, id: impl Into<String>, label: impl Into<Text>,
                          default: impl Into<Text>) -> DropdownField;
}
pub const DEFAULT_LEVEL: &str = "default";
pub fn parse_override(value: &str) -> Result<Option<Level>, UnknownLevel>;
```

The override is kept as the name of the level, a JSON string, in `log_level.json` of the
configuration directory, through `ConfigStore` (atomic write, mode 0600). `init` and
`init_with_level` read it synchronously at start, before the driver runs anything else; a
file that is not a level is ignored with a warning after the output is set up.

### Expert settings behind a checkbox

`DeviceSetupFlow::with_log_level(log)` adds a checkbox `expert` to the menu of a
reconfiguration. Ticked, the flow shows the expert page instead of doing the chosen action:
the dropdown `log_level` with "Default (<default level>)" and the levels. Showing it instead
of the action keeps the meaning of the menu simple: a user who ticks "Expert settings" wants
those. An action "log level" among add, remove and reset was rejected by the maintainer:
it is not a normal setup option.

## Risks / Trade-offs

The change writes a file to the config directory:

- [The file cannot be written] → the level is set for the running driver all the same; the
  setup fails with `not_stored`, and the user knows it is not kept.
- [The file holds something else] → ignored with a warning; the default level applies.
- [The user forgets the override] → it stays, by design; the expert page shows it selected,
  and "Default" names the level it goes back to. Debug logs slow the driver; the page says so.
- [Tests write to the config directory] → `UC_CONFIG_HOME` cannot be set in tests
  (`unsafe_code` is forbidden); the end-to-end test keeps what was there and puts it back.

## Migration Plan

Additive. Verification: unit tests of `LogHandle` with a file in a temporary directory, the
end-to-end test in `tests/device_setup.rs` with the Remote simulator; built with all features
and with none.

## Open Questions

None.
