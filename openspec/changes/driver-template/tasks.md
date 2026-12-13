# Tasks

## 1. Template

- [x] 1.1 `template/`: `cargo-generate.toml`, `Cargo.toml`, `driver.json`, `src/main.rs`, `README.md`, `.gitignore`
- [x] 1.2 `template/package.sh`: build with cross, pack the archive
- [x] 1.3 `template/.github/workflows/build.yml`: check, pack, release on a tag

## 2. Repository (independent of 1 except for the paths)

- [x] 2.1 `Cargo.toml`: exclude `template` from the workspace
- [x] 2.2 `.github/workflows/template.yml`, weekly and on demand: generate, build against the checkout, pack
- [x] 2.3 `README.md`, `docs/porting.md`, `CHANGELOG.md`

## 3. Gates

- [x] 3.1 Generate, build and pack locally; list the archive; `openspec validate --changes --strict`

## Workflow follow-up

- Archive the change after its pull request has merged to `main`.
