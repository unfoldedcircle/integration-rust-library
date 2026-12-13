# Tasks

## 1. Engine

- [x] 1.1 `src/engine/core.rs`: `Instance`; instances in `DeviceRecord` and `EntityRecord`; checks in `add_entity`, `remove_device`, `redefine_entity`, `SetConnection`, `UpdateEntity`, `RemoveEntity`; unit test
- [x] 1.2 `src/engine/mod.rs`: instances in the commands; no handler or channel removed for another instance

## 2. Handles (depends on 1)

- [x] 2.1 `src/device.rs`, `src/integration.rs`: the device instance in `DeviceHandle` and its calls
- [x] 2.2 `src/entity/handle.rs`: the entity instance in `EntityHandle` and its calls; docs
- [x] 2.3 `tests/devices.rs`: old device and entity handles change nothing

## 3. Docs and gates

- [x] 3.1 `CHANGELOG.md`
- [x] 3.2 fmt, clippy with all features, the affected tests, `openspec validate --changes --strict`

## Workflow follow-up

- Archive the change after its pull request has merged to `main`.
