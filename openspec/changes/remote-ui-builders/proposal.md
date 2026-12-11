# Proposal

## Why

A remote entity can propose which commands the physical buttons of the Remote send and which
pages of on-screen buttons it shows. Both are nested structures that a driver gives as
unchecked JSON today. A mistake in them, a misspelled command, an item outside the grid, is
dropped by the Remote with a line in its log, which a driver developer does not see.

## What Changes

- Typed builders for the button mapping and the user interface pages of a remote entity, in
  the new module `ucr_integration::entity::ui`: `ButtonMapping`, `PhysicalButton`, `UiCommand`,
  `UserInterface`, `Page`, `Item`, `Toggle`, `Background`, `BackgroundScale`,
  `BackgroundAlign`. The types can also be read from JSON in the format of the API.
- The library checks them, and the simple commands, when the entity is added or redefined, and
  reports the first problem as `Error::InvalidEntity`.
- **BREAKING** for code written against the unreleased `main`:
  `Entity<Remote>::with_button_mapping` and `with_user_interface` take the typed values instead
  of `serde_json::Value`. A driver with JSON reads it with `serde_json::from_value` first.

Not in this change: the user interface widgets that belong to other entities (media player,
sensor, slider and others), which a remote entity cannot use; the web view entity.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `entity-kinds`: the button mapping and the pages of a remote entity are typed and checked.

## Impact

- Integration API 0.20.0: the `button_mapping` and `user_interface` options of the remote
  entity (`doc/entities/entity_remote.md`, schemas `DeviceButtonMapping` and `UserInterface`).
  Nothing changes on the wire. The power switch item needs Remote firmware 2.15.0 and page
  backgrounds a recent Remote; older Remotes ignore or drop them, which the documentation of
  the builders says.
- No new dependencies.
