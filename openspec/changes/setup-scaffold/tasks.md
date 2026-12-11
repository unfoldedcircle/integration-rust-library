# Tasks

## 1. Store

- [ ] 1.1 `src/config/devices.rs` (module `config` becomes a directory): `DeviceConfig`, `DeviceStore`, `DeviceChanges`, `DeviceChange`; unit tests

## 2. Flow

- [ ] 2.1 `src/setup/mod.rs`, `src/engine/mod.rs`: `SetupContext::aborted`
- [ ] 2.2 `src/setup/devices.rs`: `DeviceSetup`, `Candidate`, `DeviceSetupFlow`, the texts
- [ ] 2.3 `tests/device_setup.rs`: the flows end to end with the simulated Remote
- [ ] 2.4 `examples/devices.rs`, `README.md`, `CHANGELOG.md`

## 3. Gates

- [ ] 3.1 Run the verification lines of `openspec/config.yaml` and `openspec validate --changes --strict`; all pass

## Workflow follow-up

- Archive the change after its pull request has merged to `main`.
