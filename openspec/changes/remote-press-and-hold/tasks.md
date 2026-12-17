# Tasks

## 1. The interface

- [x] 1.1 `src/entity/remote.rs`: `RemoteFeature::PressAndHold`, `with_press_and_hold`, `RemoteCommand::{Hold, Release, Stop}`, `ReleaseReason`, `stop_send` parsed as `Stop`, `held`; `src/entity/mod.rs`: the hidden `EntityKind::held`

## 2. The engine

- [x] 2.1 `src/engine/core.rs`: holds by lane, keep-alives answered, `StartHoldTimer` / `HoldTimeout`, `EndHold` on release, timeout, disconnect, standby, another command of the lane and removal; tests
- [x] 2.2 `src/entity/worker.rs`: `HoldTicket`, the hold slot of a lane: release when the ticket ends, before another job, at removal and when the queue closes; a hold that ended while queued is not passed on; tests
- [x] 2.3 `src/engine/mod.rs`: tickets for holds, the keep-alive timer, `EndHold`, release of all holds at the end of the engine within 1 s

## 3. Tests, docs and gates

- [x] 3.1 `tests/press_and_hold.rs`: feature, tap-hold-release, keep-alive limit, disconnect, another command, shutdown
- [x] 3.2 The entities chapter of the book, `device.rs` ordering docs, the example `long_command`, CHANGELOG, gates

## Workflow follow-up

- Archive the change after its pull request has merged to `main`.
