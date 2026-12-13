# Tasks

## 1. Logging

- [x] 1.1 `src/logging.rs`: default and override, `override_level`, `default_level`, `overridden_level`, `override_field`, `parse_override`, `DEFAULT_LEVEL`; the override read at start; rustdoc; unit test with a temporary file

## 2. Flow (depends on 1, and on change `device-backup`)

- [x] 2.1 `src/setup/devices.rs`: `DeviceSetupFlow::with_log_level`, the checkbox `expert`, the expert page; rustdoc
- [x] 2.2 `locales/*.json`: `setup.devices.expert.*` in all languages
- [x] 2.3 `tests/device_setup.rs`: override and set back through the expert page; `examples/devices.rs`
- [x] 2.4 `CHANGELOG.md`

## 3. Gates

- [x] 3.1 fmt, clippy and tests with all features and with none, docs, `openspec validate --changes --strict`

## Workflow follow-up

- Archive the change after its pull request has merged to `main`.
