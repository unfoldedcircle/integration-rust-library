# Design

## Context

Current State Analysis at commit `e296eb4` (`main` with the archive of `setup-merge-stored`),
paths relative to `crates/ucr-integration/`:

- `src/setup/devices/runner.rs:322` reads the configured devices for the device page; the setup
  copies the chosen device from that list. `pair` (`:549`) calls the driver's `pair`.
- `store` (`:742`) stores `Mode::Replace` with `DeviceStore::replace`, `Mode::Add` with
  `add_all`, both without `merge`; `Put` goes through `DeviceStore::put` with `merge`.
- `src/config/devices.rs` `change` computes the new list under the write lock.

## Goals / Non-Goals

**Goals:** a driver keeps what it stored for a device that is paired again, and can tell its own
changes from the setup's.

**Non-Goals:** merging a restored backup; a field-by-field conflict report.

## Decisions

- **`before` is the device as the setup took its copy.** The run keeps the list of devices it
  read on the device page, or, without one, the list when the first pairing or an own action
  starts (the action from the review of #157: without it, an action without a device that
  returns a stored device got `None`, and a `merge` that keeps the stored value dropped the
  action's change). After a pairing, `edited` is what `pair` returned, so only the values that
  `pair` and the settings pages set are worth comparing; the rustdoc says so. `merge`
  gets the entry with the stored device's id, or `None` if that device was stored only later.
  What differs between `before` and `stored` is the driver's; between `before` and `edited`,
  the setup's. Alternative: document a rule without `before`; rejected, the driver can't know.
- **A paired device is merged under the write lock,** like `put`: `replace_merged` for a first
  setup or a reset, `add_all` with `merge` for an add. A restored backup keeps `replace`.
- **Three arguments, not a struct:** a struct would ease a fourth later, but `merge` is new and
  the arguments are plain.

## Risks / Trade-offs

- [A driver's `merge` was written for paired devices never reaching it] → `merge` is unreleased;
  the default is still `edited`.
