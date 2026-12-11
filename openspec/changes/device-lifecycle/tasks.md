# Tasks

Groups 1 and 2 touch disjoint files. Group 3 depends on both, group 4 on 3.

## 1. Devices in the core (no I/O)

- [x] 1.1 `src/engine/core.rs`: device records, the device of an entity, the effective state (overlay) in `publish`, `get_entity_states` and the replay; connection changes with the `entity_change` events and the aggregated device state; device removal; the session's `connected` flag; the wanted computation and `Effect::Wanted`
- [x] 1.2 Unit tests, input → effects: duplicate device; entity for an unknown device; removing a device removes and announces its entities; unreachable and connecting make entities `UNAVAILABLE` in events and states; updates meanwhile are kept and the state is not sent; back to connected sends the kept state or `UNKNOWN`; disconnected sends nothing; entities without a device are untouched; aggregate for each combination and after removal; a manual device state until the next change; wanted for subscribe, unsubscribe, standby, `disconnect`/`connect`, connection loss, a second Remote, an entity added to a subscribed id, and only for the device concerned

## 2. Command lanes (no I/O beyond channels)

- [x] 2.1 `src/entity/worker.rs`: the lane (job queue, control queue, type-erased handlers, removal by token) in place of the worker; unit tests: order across two entities of a lane, handler error, panic, timeout, job for an entity without a handler (404), jobs of a removed entity (404) while another entity of the lane keeps working

## 3. Engine task and public handles

- [x] 3.1 `src/engine/mod.rs`: commands for adding and removing a device and setting its connection; entity links with the removal token; the watch senders and `Effect::Wanted`
- [x] 3.2 `src/device.rs`: `DeviceHandle`, `DeviceConnection`, `Wanted` with rustdoc and a compiled example; `src/integration.rs`: `add_device`, `add_entity` on a lane of its own; `src/error.rs`: the new variants; re-exports in `src/lib.rs`

## 4. End-to-end tests, example, documentation

- [x] 4.1 `crates/ucr-integration/tests/devices.rs`: every scenario of `device-lifecycle` through the simulator
- [x] 4.2 `crates/ucr-integration/examples/device.rs`: a device with two entities that connects along the wanted signal; `CHANGELOG.md` entries; README list updated
- [x] 4.3 Run the verification lines of `openspec/config.yaml` and `openspec validate --changes --strict`; all pass

## Workflow follow-up

- Archive the change after its pull request has merged to `main`.
