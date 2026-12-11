# Tasks

## 1. Toolchain and dependency

- [ ] 1.1 `Cargo.toml`, `.github/workflows/ci.yml`, `openspec/config.yaml`: Rust 1.92 as the minimum, 1.93 in CI; `formatjs_icu_messageformat`

## 2. Catalogs

- [ ] 2.1 `src/i18n.rs`: `Catalog`, `CatalogBuilder`, `Args`, `CatalogError`; unit tests
- [ ] 2.2 `build.rs`, `locales/`: the catalog of the library with every document of the directory; a unit test that reads it
- [ ] 2.3 `src/setup/mod.rs`, `src/setup/values.rs`: the three messages of the library from its catalog
- [ ] 2.4 `README.md`, `CHANGELOG.md`, ADR 0009 with its index entry

## 3. Gates

- [ ] 3.1 Run the verification lines of `openspec/config.yaml` and `openspec validate --changes --strict`; all pass

## Workflow follow-up

- Archive the change after its pull request has merged to `main`.
