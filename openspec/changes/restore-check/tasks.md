# Tasks

## 1. Check of a backup

- [x] 1.1 `src/setup/devices/mod.rs`: `DeviceSetup::check_restore`, accepting by default
- [x] 1.2 `src/setup/devices/runner.rs`: the restore step calls it before `Change::Replace`; an `InvalidInput` error shows the page again
- [x] 1.3 `tests/device_setup.rs`: a refused backup changes nothing and shows the driver's message; an accepted one replaces the devices

## 2. Docs and gates

- [x] 2.1 Setup reference of the book, CHANGELOG, gates

## Workflow follow-up

- Archive the change after its pull request has merged to `main`.
