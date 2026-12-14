# Tasks

## 1. Connections

- [x] 1.1 `src/transport.rs`, `src/integration.rs`: `max_connections`, the shared limit, the check in `bind`
- [x] 1.2 `tests/server.rs`: the limit test

## 2. Malformed count

- [x] 2.1 `src/engine/core.rs`: a voice frame resets the count; test

## 3. Property tests

- [x] 3.1 `src/protocol/trace.rs`, `src/strategies.rs`: every secret, the hidden check, text from JSON
- [x] 3.2 `src/discovery/avahi.rs`: lines without a panic

## 4. Docs and gates

- [x] 4.1 `CHANGELOG.md`
- [x] 4.2 fmt, clippy with all features, the affected tests, `openspec validate --changes --strict`

## Workflow follow-up

- Archive the change after its pull request has merged to `main`.
