# Tasks

## 1. Definitions and metadata

- [x] 1.1 `src/metadata.rs`, `src/integration.rs`, `src/error.rs`: lengths and release date; tests
- [x] 1.2 `src/entity/ir_emitter.rs`, `src/entity/voice_assistant.rs`, `src/entity/rules.rs`: port and voice rules; tests
- [x] 1.3 `src/entity/rules.rs`, `src/entity/ui.rs`, `src/entity/remote.rs`, `src/entity/media_player.rs`: command names up to 60, a warning over 20; tests

## 2. Runtime

- [x] 2.1 `src/transport.rs`, `tests/server.rs`: the idle close at the timeout
- [x] 2.2 `src/setup/form.rs`: the nearest limit for a number that cannot be sent
- [x] 2.3 `src/setup/devices.rs`, `locales/*.json`, `tests/device_setup.rs`: a backup without an id

## 3. Docs and gates

- [x] 3.1 `CHANGELOG.md`
- [x] 3.2 fmt, clippy with all features, the affected tests, `openspec validate --changes --strict`

## Workflow follow-up

- Archive the change after its pull request has merged to `main`.
