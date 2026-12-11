# Tasks

## 1. Wake signal

- [x] 1.1 `src/engine/core.rs`, `src/engine/mod.rs`: count per device how often a Remote starts to use it; unit tests
- [x] 1.2 `src/device.rs`: `Wanted::woken`; `Wanted::changed` waits for a change of the value

## 2. Supervisor

- [x] 2.1 `src/supervisor.rs`: `Supervisor`, `SupervisorHandle`, `Link`, `ConnectError`, the delay with unit tests
- [x] 2.2 `tests/supervisor.rs`, wake tests in `tests/devices.rs`
- [x] 2.3 `examples/supervisor.rs`, `README.md`, `CHANGELOG.md`

## 3. Gates

- [x] 3.1 Run the verification lines of `openspec/config.yaml` and `openspec validate --changes --strict`; all pass

## Workflow follow-up

- Archive the change after its pull request has merged to `main`.
