# Tasks

## 1. Engine

- [x] 1.1 `src/engine/core.rs`: keep `core` and `os` of the version answer; `release_at_least`; the delay in the `SetupRequest`; unit tests for the comparison and the delay per version

## 2. Flow (depends on 1)

- [x] 2.1 `src/setup/mod.rs`: `SETUP_PAGE_DELAY`, the wait in `show` from the last answer; unit test with the paused clock
- [x] 2.2 `crates/ucr-integration-testing/src/lib.rs`: `core_version`, `os_version`, current defaults
- [x] 2.3 `tests/setup.rs`: an older Remote gets the next page after the pause
- [x] 2.4 `CHANGELOG.md`

## 3. Review follow-up

- [x] 3.1 `src/setup/mod.rs`: `Pace` shared with the result task; dropped answers start the wait; the result waits; unit tests with the paused clock
- [x] 3.2 `crates/ucr-integration-testing/src/lib.rs`: say when the driver learns the versions; comments on the request loops of `tests/setup.rs`
- [x] 3.3 `CHANGELOG.md`: the entry under Added

## 4. Gates

- [x] 4.1 fmt, clippy with all features, the affected tests, `openspec validate --changes --strict`

## Workflow follow-up

- Archive the change after its pull request has merged to `main`.
