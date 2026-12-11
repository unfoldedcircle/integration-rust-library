# Tasks

## 1. Wake signal

- [ ] 1.1 `src/engine/core.rs`, `src/engine/mod.rs`: count per device how often a Remote starts to use it; unit tests
- [ ] 1.2 `src/device.rs`: `Wanted::woken`; `Wanted::changed` waits for a change of the value

## 2. Supervisor

- [ ] 2.1 `src/supervisor.rs`: `Supervisor`, `SupervisorHandle`, `Link`, `ConnectError`, the delay with unit tests
- [ ] 2.2 `tests/supervisor.rs`, wake tests in `tests/devices.rs`
- [ ] 2.3 `examples/supervisor.rs`, `README.md`, `CHANGELOG.md`

## 3. Gates

- [ ] 3.1 Run the verification lines of `openspec/config.yaml` and `openspec validate --changes --strict`; all pass

## Workflow follow-up

- Archive the change after its pull request has merged to `main`.
