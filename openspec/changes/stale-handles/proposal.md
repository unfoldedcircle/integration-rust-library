# Proposal

## Why

Drivers remove devices and entities and add them again with the same id, for example when the
user reconfigures or re-pairs a device in the setup. A task of the old device that still runs
holds the old handles. Issue #20 found where such an old handle still reaches the new device
or entity:

- An old `EntityHandle` updates, redefines and removes the new entity with the same id: the
  engine finds entities by id only.
- An old `DeviceHandle` checks once that its device exists, then sends the add. If the device
  is removed and added again in between, the engine adds the entity to the new device, with its
  commands on the queue of the old one.
- An old `DeviceHandle::remove` removes the new device with the same id (found while testing).

## What Changes

- Each device and entity gets a number when it is added that no other gets (an instance). Its
  handle carries the number, and the engine acts on a handle's call only if the device or entity
  with that id is that instance.
- An old handle's update, connection and remove do nothing; its add of an entity fails with
  `Error::UnknownDevice`; its redefine fails with `Error::UnknownEntity`.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `device-lifecycle`: the handle of a removed device also removes nothing, and its add fails
  also when the device is replaced while the add is on its way.
- `entity-registry`: the handle of a removed entity changes nothing of an entity added later
  with the same id.

## Impact

- Integration API: none.
- No new crates, no public API change; the handles behave as their docs say for devices since
  #55, now for entities too.
