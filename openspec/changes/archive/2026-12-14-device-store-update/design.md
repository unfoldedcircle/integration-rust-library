# Design

## Context

Current State Analysis, measured at commit `ae81767` (`main`), paths relative to
`crates/ucr-integration/`:

- `DeviceStore::change` (`src/config/devices.rs:257-282`) takes the `writing` lock, changes a copy
  of the list, writes it and then publishes it. `get` (`:166-169`) and `add_or_update`
  (`:187-195`) are separate calls, so a change between them is lost.
- `DeviceChanges::difference` (`src/config/devices.rs:319-340`) keeps the list as the reader knows
  it and returns `DeviceChange::Updated(new)`; the old value is in `known` and is overwritten.
- `DeviceStore::with` (`:142-152`) and `replace` (`:228-238`) skip a second device with the same
  id without a log line.
- `ConfigStore::store` (`src/config/mod.rs:161-166`) maps a `serde_json` error to
  `ConfigError::Format` with line 0 and column 0, and drops the message.

## Goals / Non-Goals

**Goals:** a driver's change to a device never undoes a setup's change; a driver sees what
changed; a dropped duplicate and a failed write are explained.

**Non-Goals:** moving an unreadable file aside (declined in #24: the driver decides, for
example with a migration).

## Decisions

### `update` runs inside `change`

The closure gets the device from the list that `change` reads under the lock. If the closure
changes the id, the device keeps its place and another device with that id is removed, as in
`replace_one`; the list keeps one device per id. A missing id changes nothing and returns
`false`.

### `Updated { old, new }`

The reader already keeps the old value in `known`; it is moved out instead of overwritten. A
struct variant names both values, so a match reads `Updated { old, new }`.

### `Unwritable` instead of `Format`

A write error comes from the type of the value, not from the file, so its message quotes no
stored content and is kept. A new variant keeps `Format` for files only.

## Verification

- `update`: the device changes in place and in the file; a missing id; a changed id replaces the
  other device; a setup's change stored while `update` waits for the lock is kept.
- `Updated` carries the old values in the existing change tests and the setup test.
- `Unwritable`: a map with tuple keys fails with the reason and writes no file.
