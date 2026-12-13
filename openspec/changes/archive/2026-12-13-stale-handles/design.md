# Design

## Context

Current State Analysis, measured at commit `61962fc` (`main`), paths relative to
`crates/ucr-integration/`:

- `DeviceHandle::device` (`src/device.rs:134`) refuses an add if the device's `wanted` channel
  is closed, then the add travels through the lane registration and the engine queue
  (`src/entity/handle.rs:91-127`); the engine looks the device up by id
  (`src/engine/core.rs:485-503`).
- `EntityHandle` (`src/entity/handle.rs:212`) has the id only; `update`, `redefine` and `remove`
  send it (`:243-296`), and the engine acts on whatever entity has that id
  (`src/engine/core.rs:594-601`, `:531`, `src/engine/mod.rs:308-316`).
- `DeviceHandle::remove` sends the id (`src/device.rs:237-247`); the engine removes whatever
  device has it (`src/engine/mod.rs:291-301`).

## Goals / Non-Goals

**Goals:** a handle reaches only the device or entity it was returned for.

**Non-Goals:** telling the driver that its handle is stale beyond the errors it already gets.

## Decisions

### An instance number per device and entity

`Instance(u64)`, from a process-wide counter, is made when the handle is made and sent with the
add. The core keeps it in `DeviceRecord` and `EntityRecord`. Every call of a handle carries it:
the add of an entity carries the instance of the entity and of its device, `SetConnection`,
`UpdateEntity`, `RemoveEntity`, `RedefineEntity` and `RemoveDevice` carry theirs. The engine
checks the instance where it looks the id up, in the same step, so there is no window between a
check and the use.

Alternative: closing a channel per entity, as for devices since #55. A check on the handle's side
still leaves the window between the check and the engine; the instance closes it.

### What an old handle gets

The behaviour a handle of a removed device or entity already has: updates, connections and
removes do nothing; an add fails with `UnknownDevice`; a redefine with `UnknownEntity`.

## Risks / Trade-offs

- One `u64` more per handle and message. Negligible.

## Failure Mode Analysis

| Failure | Effect | Handling |
|---|---|---|
| Device replaced while an add travels | add refused | instance check in the engine |
| Old entity handle updates | ignored | instance check |
| Old device handle removes | nothing removed | instance check before the channel is closed |

## Verification

- Unit test: every call with another instance leaves the device and entity alone.
- `tests/devices.rs`: an old device handle's remove keeps the new device; an old entity handle's
  update, redefine and remove do not reach the new entity, the new handle works. Both fail
  without the change.
