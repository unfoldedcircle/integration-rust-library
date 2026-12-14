# Tasks

## 1. Lane

- [x] 1.1 `src/entity/worker.rs`: `Job::arrived`; the deadline from it; a job whose time ran out is answered 408 and not run; unit tests with the paused clock
- [x] 1.2 `src/engine/mod.rs`: the arrival time in the job

## 2. Docs (depends on 1)

- [x] 2.1 `src/entity/handle.rs`, `src/integration.rs`: the handler and `command_timeout` docs
- [x] 2.2 `examples/long_command.rs`: stop between two sends with a `CancellationToken`
- [x] 2.3 `docs/porting.md`, `CHANGELOG.md`

## 3. Gates

- [x] 3.1 fmt, clippy with all features, the affected tests, `openspec validate --changes --strict`

## Workflow follow-up

- Archive the change after its pull request has merged to `main`.
