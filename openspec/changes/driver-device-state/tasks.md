# Tasks

## 1. Device state

- [ ] 1.1 `src/engine/core.rs`: no device state from device connections; `CONNECTED` at the start; unit tests
- [ ] 1.2 `src/device.rs`, `src/integration.rs`, `src/state.rs`: rustdoc
- [ ] 1.3 `tests/devices.rs`, `tests/messages.rs`: end to end; `CHANGELOG.md`, ADR 0010 with its index entry

## 2. Supervisor

- [ ] 2.1 `src/supervisor.rs`: `Connecting` when an attempt starts; module documentation
- [ ] 2.2 `tests/supervisor.rs`, `examples/`: entity states instead of the device state of the driver

## 3. Gates

- [ ] 3.1 Run the verification lines of `openspec/config.yaml` and `openspec validate --changes --strict`; all pass

## Workflow follow-up

- Archive the change after its pull request has merged to `main`.
