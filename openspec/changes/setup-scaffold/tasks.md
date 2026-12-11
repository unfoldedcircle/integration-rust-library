# Tasks

## 1. Store

- [x] 1.1 `src/config/devices.rs` (`src/config.rs` becomes `src/config/mod.rs`): `DeviceConfig`, `DeviceStore`, `DeviceChanges`, `DeviceChange`; unit tests

## 2. Flow

- [x] 2.1 `src/setup/mod.rs`, `src/engine/mod.rs`: `SetupContext::aborted`
- [x] 2.2 `src/setup/devices.rs`: `DeviceSetup`, `Candidate`, `DeviceSetupFlow`, the texts
- [x] 2.3 `tests/device_setup.rs`: the flows end to end with the simulated Remote
- [x] 2.4 `examples/devices.rs`, `README.md`, `CHANGELOG.md`

## 3. Gates

- [x] 3.1 Run the verification lines of `openspec/config.yaml` and `openspec validate --changes --strict`; all pass

## Workflow follow-up

- Archive the change after its pull request has merged to `main`.
