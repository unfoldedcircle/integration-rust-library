# Tasks

## 1. Engine

- [x] 1.1 `src/engine/position.rs`: remove `count_on`, `reported` and `Now`; add `stamp`; unit tests
- [x] 1.2 `src/engine/core.rs`, `src/engine/mod.rs`: remove `current()` and `position_at`; the time of the input as `SystemTime`; `stamp` when an entity is added or updated; core tests

## 2. Docs and tests (depends on 1)

- [x] 2.1 `src/entity/media_player.rs`: docs of `position` and `position_updated_at`
- [x] 2.2 `tests/media.rs`: the position as reported, the added time
- [x] 2.3 `docs/porting.md`, `CHANGELOG.md`

## 3. Gates

- [x] 3.1 fmt, clippy with all features, the affected tests, `openspec validate --changes --strict`

## Workflow follow-up

- Archive the change after its pull request has merged to `main`.
