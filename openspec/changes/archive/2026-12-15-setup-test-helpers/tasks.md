# Tasks

## 1. Library

- [x] 1.1 Feature `testing`; `src/setup/script.rs`: `SetupScript`, `ShownPage`; `SetupContext::show` answers from a script; `wait_for` marks its page
- [x] 1.2 Unit tests: forms in order, by id or title; confirm, decline, wait; abort; panics for an unexpected page, a missing answer, a reply of the wrong kind; what the driver sees
- [x] 1.3 `tests/device_setup.rs`: `discover`, `pair` and `action` of a `DeviceSetup` with a script

## 2. Simulator

- [x] 2.1 `src/setup.rs`: `start_setup`, `SetupSession`, `SetupPage`, `SetupStep`, `SetupResult`
- [x] 2.2 `tests/setup.rs`: a setup with a wrong PIN, an unexpected page, a decline, a failure and an abort

## 3. Docs and gates

- [x] 3.1 Rustdoc, README of both crates, CHANGELOG
- [x] 3.2 Gates

## Workflow follow-up

- Archive the change after its pull request has merged to `main`.
