# Design

## Context

Current State Analysis at commit `7cbc96b` (`main`), paths relative to `crates/ucr-integration/`:

- `src/setup/devices/runner.rs:356-357` takes the configured device from `flow.devices.all()`
  into the run; `store` (`:773`) puts it back with `DeviceStore::replace_one`, an own action
  with `replace_one`, `replace` (single device) or `add_or_update`.
- `src/config/devices.rs` `change` computes the new list under the write lock from the list as
  it is then.

## Goals / Non-Goals

**Goals:** a driver can keep what it stored for a device while the user was on a settings page
or in an own action.

**Non-Goals:** a general merge of paired or restored devices; detecting conflicts.

## Decisions

- **A hook on `DeviceSetup`, called inside the store's change.** `DeviceStore::replace_one`
  becomes `put(id, device, only, merge)`: it finds the stored device with the id and merges under
  the write lock, so a driver update between reading and writing cannot be lost. `merge` is a
  plain function without I/O, as it runs while the store is changed.
- **Default `edited`,** today's behaviour. Alternative: re-run `apply_settings` on the stored
  device with the recorded answers; rejected, it may do I/O and the pages build on each other.

## Risks / Trade-offs

- [A driver forgets to keep the id of `edited` in `merge`] → documented; the stored list then
  has the id `merge` returns, as with any returned device.
