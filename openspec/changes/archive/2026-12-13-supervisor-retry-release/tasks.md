# Tasks

## 1. Supervisor

- [x] 1.1 `src/supervisor.rs`: retries counted in a `watch` channel, marked seen at each attempt; no grace before `connected`; docs of `retry`, `release_grace`, `Link::released`
- [x] 1.2 `tests/supervisor.rs`: a retry during an attempt; a release before the connection is up

## 2. Docs and gates

- [x] 2.1 `CHANGELOG.md`
- [x] 2.2 fmt, clippy with all features, the affected tests, `openspec validate --changes --strict`

## Workflow follow-up

- Archive the change after its pull request has merged to `main`.
