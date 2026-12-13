# Design

## Context

Current State Analysis, measured at commit `173d88d` (`feat/setup-abort-signal`), paths
relative to `crates/ucr-integration/`:

- `DeviceSetupFlow::run` stores an empty list before `add` for a first setup
  (`src/setup/devices.rs:462-464`), and the action `reset` does the same (`:309-312`).
- `add` leaves out found devices whose id is configured (`:416-421`) and stores what `pair`
  returns with `add_or_update` (`:437-438`), which replaces a device with the same id.
- `configure` stores what `reconfigure` returns with `add_or_update` (`:318-323`): another
  id adds a device or replaces another one; the chosen device stays. The rustdoc of
  `DeviceSetup::reconfigure` documents this (`:135`).
- `DeviceStore::change` (`src/config/devices.rs:237-247`) holds the write lock, writes the
  file through `spawn_blocking` (`src/config/mod.rs:186-190`) and then updates the `watch`
  list. A flow dropped 5 s after an abort (`src/setup/mod.rs:37`) can be dropped between the
  two.
- The tests expect the old behaviour: `Removed` at the start of a first setup and a reset
  (`tests/device_setup.rs:253`, `:293`, `:380`), and the abort test starts with an empty list
  (`:549`).

## Goals / Non-Goals

**Goals:** no setup that ends without a new device changes the stored devices; a device never
replaces another one by surprise; the file and the list in memory always agree.

**Non-Goals:** a device with several ids (a `matches` hook), driver actions in the menu, a
restore in the first setup.

## Decisions

### Replace after pairing

`add(ctx, to_others: false)` ends with `DeviceStore::replace(vec![device])` instead of
`add_or_update`, after the abort check of `store`. The followers get the removal of the old
devices and the new device together, after the pairing. In a first setup the configured
devices are not left out of the choice: the user may set up the same device again.

### Refuse a configured id

After `pair` in add mode, a device whose id is configured is refused with
`SetupError::already_configured()`. The found devices exclude configured ids, so the driver
changed the id; storing it would overwrite the other device. After `reconfigure`, an id that
differs from the chosen one and is configured is refused the same way.

### Replace the chosen device in its place

`DeviceStore::replace_one(id, device)` (crate-private) puts the device in the place of the one
with `id`, or adds it, and drops another device with the new id. The flow refuses that case
before; the store keeps one device per id regardless. Crate-private: no driver asked for it,
and `replace` covers a driver's own flow.

### A started write completes

`change` takes the lock as an owned guard, computes the new list, and then spawns a task that
writes the file and updates the list while it holds the guard. The caller awaits the task. If
the caller is dropped before the lock, nothing happens; after it, the task completes. A panic
of the task is resumed in the caller; a cancelled task (runtime shutdown) is an I/O error.

### Review of the pull request

- **`reconfigure` writes back the copy taken at the menu.** If the running driver stores a
  value for the same device while the user answers, the result of `reconfigure` overwrites
  it. Not changed: a generic merge is not possible, and failing would make the user repeat
  the setup for a rare race. The result of the user's reconfiguration wins, and the rustdoc
  of `DeviceSetup::reconfigure` says so.
- **The id check of add mode runs outside the write lock.** A clash needs the driver to add
  the same id itself during the setup. Not changed; the refusal logs a warning with both
  ids, since the device has been paired by then.
- **The configured devices stay connected during a first setup and a reset.** A consequence
  of storing only at the end. The rustdoc of `DeviceSetup::pair` says so, and that a device
  with the same id comes back as `DeviceChange::Updated`.
- **The guarantee that a started write completes** is in the rustdoc of `DeviceStore`, and
  the rustdoc of the flow says "aborted before its result is stored".
- **The changelog** names the behaviour in the `Added` entries: nothing of it is released.

## Risks / Trade-offs

Failure Mode Analysis for the store:

- [The caller is dropped while the task writes] → the task completes; the next change waits
  for the lock and starts from the new list.
- [The write fails] → the list stays as it was and the caller gets the error, as before.
- [The runtime shuts down during a write] → the file is written by the blocking pool or not;
  the list in memory dies with the process.

## Migration Plan

None. Drivers that relied on the empty list during a first setup: none known; the rustdoc
promised the opposite.

## Open Questions

None.
