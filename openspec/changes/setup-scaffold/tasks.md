# Tasks

## 1. Store

- [x] 1.1 `src/config/devices.rs` (`src/config.rs` becomes `src/config/mod.rs`): `DeviceConfig`, `DeviceStore`, `DeviceChanges`, `DeviceChange`; unit tests

## 2. Flow

- [x] 2.1 `src/setup/mod.rs`, `src/engine/mod.rs`: `SetupContext::aborted`
- [x] 2.2 `src/setup/devices.rs`: `DeviceSetup`, `Candidate`, `DeviceSetupFlow`, the texts
- [x] 2.3 `tests/device_setup.rs`: the flows end to end with the simulated Remote
- [x] 2.4 `examples/devices.rs`, `README.md`, `CHANGELOG.md`
- [x] 2.5 After review: the texts of the flow from the catalog of the library (`locales/*.json`, keys `setup.devices.*`), `DeviceSetupFlow::with_texts`; the page texts of the examples `setup` and `devices` from catalogs

## 3. Gates

- [x] 3.1 Run the verification lines of `openspec/config.yaml` and `openspec validate --changes --strict`; all pass

## Workflow follow-up

- Archive the change after its pull request has merged to `main`.
