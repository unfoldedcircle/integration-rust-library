# Tasks

## 1. Parameters

- [x] 1.1 `src/entity/params.rs`: `at_most`; unit test
- [x] 1.2 `src/entity/remote.rs`: `repeat`, `delay` and `hold` with `at_most`; test with values far over the limit
- [x] 1.3 `src/entity/ir_emitter.rs`: `repeat` with `at_most`, 0 as 1; tests

## 2. Error code

- [x] 2.1 `src/entity/mod.rs`, `tests/commands.rs`: `INTERNAL_ERROR` for `Failed`

## 3. Docs and gates

- [x] 3.1 `CHANGELOG.md`
- [x] 3.2 fmt, clippy with all features, the affected tests, `openspec validate --changes --strict`

## Workflow follow-up

- Archive the change after its pull request has merged to `main`.
