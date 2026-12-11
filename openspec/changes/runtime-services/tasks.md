# Tasks

The groups touch disjoint files except for `Cargo.toml` (1.1) and `src/integration.rs` (2 and 4).

## 1. Features and dependencies

- [x] 1.1 `Cargo.toml` files: features `mdns` and `logging` (default), `mdns-sd`, `tracing-subscriber` as optional dependencies, `tokio` feature `signal`; verify `cargo check` with default, no and all features and `cargo +1.88.0 check --lib`

## 2. Environment

- [x] 2.1 `src/env.rs`: reading the variables through a lookup closure; `src/integration.rs`: settings as options, the environment applied in `bind`, `run_until_shutdown`; `src/error.rs`: `InvalidEnvironment`; unit tests for every scenario of `environment-settings` and for the ranking

## 3. Configuration store

- [x] 3.1 `src/config.rs`: `config_dir`, `data_dir`, `ConfigStore`, `ConfigError` with rustdoc and a doctest; unit tests in a temporary directory: store and load, nothing stored, another shape, not JSON, a leftover `.tmp` file, remove, a missing directory is created

## 4. mDNS

- [x] 4.1 `src/mdns.rs` (feature `mdns`): the TXT record and service from the metadata, publishing while the driver runs, withdrawal at shutdown, `IntegrationBuilder::mdns`, `UC_DISABLE_MDNS_PUBLISH`, `UC_MDNS_LOCAL_HOSTNAME`; unit tests for the record, the host name and the switch

## 5. Logging

- [x] 5.1 `src/logging.rs` (feature `logging`): `init`, `init_with_level`, `LogHandle`, `Level`, the journal format; unit tests with a capturing writer: prefix per level, no time and colour under the journal, time and level otherwise, level change, a `log` record

## 6. Examples, documentation, gates

- [x] 6.1 Examples use `logging::init` and `run_until_shutdown`; `README.md` and `CHANGELOG.md` updated; `.github/workflows/ci.yml` needs no change (it already runs the three feature sets)
- [x] 6.2 Run the verification lines of `openspec/config.yaml` and `openspec validate --changes --strict`; run an example, stop it with SIGTERM, and check the journal prefix with `JOURNAL_STREAM=1`

## Workflow follow-up

- Archive the change after its pull request has merged to `main`.
