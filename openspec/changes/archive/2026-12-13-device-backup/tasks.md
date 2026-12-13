# Tasks

## 1. Store

- [x] 1.1 `src/config/devices.rs`: `DeviceStore::replace` with rustdoc; unit tests: replace, unchanged writes nothing, the followers see removed, changed and added devices

## 2. Flow (depends on 1)

- [x] 2.1 `src/setup/devices.rs`: the action `backup_restore` in the menu, the page with the field `config`, unchanged, restore, refused text, an id twice; rustdoc of `DeviceSetupFlow`
- [x] 2.2 `locales/*.json`: the texts `setup.devices.menu.backup_restore`, `setup.devices.backup.*` and the errors, in all languages of the catalog
- [x] 2.3 `tests/device_setup.rs`: backup unchanged, restore, not a backup, an id twice, with an empty list
- [x] 2.4 `CHANGELOG.md`, `docs/porting.md`

## 3. Gates

- [x] 3.1 fmt, clippy with all features, the affected tests, `openspec validate --changes --strict`

## Workflow follow-up

- Archive the change after its pull request has merged to `main`.
