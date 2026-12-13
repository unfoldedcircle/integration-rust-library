# Tasks

## 1. Count

- [x] 1.1 `src/engine/position.rs`: `Mark` by the wall clock; `follow` for reports and state changes; the time of a counted position; the RFC 3339 reader; fewer allocations; unit tests
- [x] 1.2 `src/engine/core.rs`: the mark in `EntityRecord`; `follow` when an entity is added or updated; the doc of `set_now`; core tests

## 2. Docs and tests (depends on 1)

- [x] 2.1 `src/entity/media_player.rs`: docs of `state`, `position`, `position_updated_at`
- [x] 2.2 `tests/media.rs`: the count from a time that cannot be read and from a past one
- [x] 2.3 `docs/porting.md`, `CHANGELOG.md`

## 3. Gates

- [x] 3.1 fmt, clippy with all features, the affected tests, `openspec validate --changes --strict`

## Workflow follow-up

- Archive the change after its pull request has merged to `main`.
