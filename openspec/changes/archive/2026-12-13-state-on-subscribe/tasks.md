# Tasks

## 1. Engine

- [x] 1.1 `src/engine/core.rs`: `Session::read_states`, set by `get_entity_states`; `subscribe_events` sends states only after it, through the requested ids; unit tests

## 2. Tests and docs (depends on 1)

- [x] 2.1 `tests/entities.rs`, `tests/supervisor.rs`: read the states before the subscription that expects events
- [x] 2.2 `docs/porting.md`, `CHANGELOG.md`

## 3. Gates

- [x] 3.1 fmt, clippy with all features, the affected tests, `openspec validate --changes --strict`

## Workflow follow-up

- Archive the change after its pull request has merged to `main`.
