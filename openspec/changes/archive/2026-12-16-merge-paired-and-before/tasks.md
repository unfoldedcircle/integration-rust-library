# Tasks

## 1. Store and flow

- [x] 1.1 `src/config/devices.rs`: `replace_merged`, and `add_all` with a merge; unit tests
- [x] 1.2 `src/setup/devices/mod.rs`: `merge(before, stored, edited)`; `runner.rs` keeps the devices before the setup and merges paired devices
- [x] 1.3 `tests/device_setup.rs`: an update of the driver during the pairing of a reset is kept; `merge` gets the device before the setup
- [x] 1.4 Review of #157: `before` also for an own action without a device; the rustdoc names the first pairing and what to compare after one; a test where the setup and the driver change the same value

## 2. Docs and gates

- [x] 2.1 Setup reference and devices chapter of the book, CHANGELOG, gates

## Workflow follow-up

- Archive the change after its pull request has merged to `main`.
