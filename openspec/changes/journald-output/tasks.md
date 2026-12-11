# Tasks

## 1. Output

- [ ] 1.1 `Cargo.toml`, `crates/ucr-integration/Cargo.toml`: the feature `journald` and `tracing-journald`
- [ ] 1.2 `src/logging.rs`: the comparison of the stream, the native layer with its priorities, the fallback; unit tests
- [ ] 1.3 `README.md`, `CHANGELOG.md`, `.github/workflows/ci.yml` if the feature matrix needs it

## 2. Gates

- [ ] 2.1 Run the verification lines of `openspec/config.yaml` and `openspec validate --changes --strict`; all pass

## Workflow follow-up

- Archive the change after its pull request has merged to `main`.
