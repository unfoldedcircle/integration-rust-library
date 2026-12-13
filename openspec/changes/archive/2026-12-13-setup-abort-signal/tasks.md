# Tasks

## 1. Signal

- [x] 1.1 `src/setup/mod.rs`: `AbortSignal`, `SetupContext::abort_signal` and `is_aborted`; remove `abort_token`; unit test with a lent context
- [x] 1.2 `src/setup/devices.rs`: use the signal

## 2. Docs

- [x] 2.1 `src/setup/mod.rs`: the cancel safety section of `SetupContext`, linked from `ask`, `ask_again`, `confirm`
- [x] 2.2 `CHANGELOG.md`
- [x] 2.3 Review: the rustdoc of `aborted` names every cause of an abort; the requirement on a question given up names the late answer of the same kind

## 3. Gates

- [x] 3.1 fmt, clippy with all features, the affected tests, docs, `openspec validate --changes --strict`

## Workflow follow-up

- Archive the change after its pull request has merged to `main`.
