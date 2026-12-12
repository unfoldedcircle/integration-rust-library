# Proposal

## Why

The command lane of a device keeps the handlers of its entities by entity id and reads new
handlers only between commands. Issue #28 shows what follows from that, and running the
cases confirms them:

- Adding an entity to a device a second time fails as it should, but the new handler
  replaces the live one in the lane and is then cancelled: every later command of the live
  entity is answered with 404.
- A handler that adds more than 8 entities to its own device waits for the lane, while the
  lane waits for the handler, until the command times out.
- Commands that wait for a removed entity run on the handler of an entity added with the
  same id afterwards. The documentation of `EntityHandle::remove` says they are not found.
- The handler of a removed entity stays in the lane until the next registration, with
  everything it holds.

Issue #20 adds a related case: a `DeviceHandle` of a removed device puts entities on its old
lane once a device with the same id exists again.

## What Changes

- The lane keeps a handler per registration, not per entity id. Every registration has a
  number of its own, and a command carries the number of the entity it was dispatched for.
- The engine cancels the registration of an add it rejects. The add cancels it only if it
  is dropped before the engine received it.
- The lane takes new registrations and removals also while a handler runs, and forgets the
  handler of a removed entity at once.
- A `DeviceHandle` of a removed device adds no entities and changes no connection.
- The documentation of `CommandHandler` says that the entities of one device wait for each
  other. A full and a closed queue of a connection are logged with different texts.
- Dispatching a command moves it into the lane instead of copying it.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `entity-registry`: a failed duplicate add on a device leaves the existing entity working.
- `device-lifecycle`: the handle of a removed device; a handler adds entities to its own
  device.
- `entity-commands`: waiting commands of a removed entity are not executed.

## Impact

- Code: `entity/worker.rs`, `entity/handle.rs`, `engine/mod.rs`, `device.rs`.
- Public API: no signature changes. `DeviceHandle::add_*` of a removed device returns
  `Error::UnknownDevice` also when a device with the same id was added again.
- No new crates, no change on the wire.
