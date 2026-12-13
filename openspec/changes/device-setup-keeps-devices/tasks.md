# Tasks

## 1. Store

- [x] 1.1 `src/config/devices.rs`: `change` writes in a task; `replace_one`; unit tests: replace in place, a write that completes after its caller stops waiting

## 2. Flow (depends on 1)

- [x] 2.1 `src/setup/devices.rs`: first setup and reset replace after pairing; refuse a configured id after `pair` and `reconfigure`; `reconfigure` with `replace_one`; rustdoc
- [x] 2.2 `tests/device_setup.rs`: first setup and reset replace at the end; nothing found keeps the device; paired as a configured device; another id from `reconfigure`; an aborted first setup keeps the stored device
- [x] 2.3 `CHANGELOG.md`
- [x] 2.4 Review: rustdoc of `discover`, `pair`, `reconfigure`, `DeviceSetupFlow` and `DeviceStore`; warnings on a refused id; an aborted reset in the abort test; `now_or_never` in the store test; the changelog lines in the `Added` entries

## 3. Gates

- [x] 3.1 fmt, clippy with all features, the affected tests, `openspec validate --changes --strict`

## Workflow follow-up

- Archive the change after its pull request has merged to `main`.
