# Tasks

## 1. Engine

- [x] 1.1 `src/engine/core.rs`: `Effect::Use`; `connect` clears `using`; the id copied only on insert; unit tests
- [x] 1.2 `src/engine/mod.rs`: apply `Effect::Use` in one `send_modify`

## 2. Supervisor (depends on 1)

- [x] 2.1 `src/device.rs`: `catch_up` returns whether the wakes moved; docs of `Wanted` and `woken`
- [x] 2.2 `src/supervisor.rs`: reset the failures at a wake at the loop top; module docs and `Link::woken`
- [x] 2.3 `tests/supervisor.rs`: a wake after the delay starts the delays over
- [x] 2.4 `src/supervisor.rs`: `MIN_GAP`; delays from the start of an attempt; `backoff` floor; tests for both

## 3. Docs and gates

- [x] 3.1 `CHANGELOG.md`
- [x] 3.2 fmt, clippy with all features, the affected tests, `openspec validate --changes --strict`

## Workflow follow-up

- Archive the change after its pull request has merged to `main`.
