# Tasks

Builds on #153 (empty entries of `RUST_LOG`), merged.

## 1. Filter and handle (`src/logging.rs`)

- [x] 1.1 `Filter` with `FromStr` (the reading of `RUST_LOG`, empty entries left out), `Display`, `From<Level>`, `level()`, and the error `UnknownFilter`
- [x] 1.2 The merge by target: built-in levels, `RUST_LOG`, the driver's filter; `set_filter`, with `set_level` as a filter of one level
- [x] 1.3 `override_filter` and `overridden_filter`; the kept file as the filter text; `override_level` and `overridden_level` on top
- [x] 1.4 `with_driver_targets`; `override_field` with the two driver items and a custom override; `parse_override` returns `Option<Filter>`
- [x] 1.4a Review of #155: driver items kept as `driver:debug` / `driver:trace` and expanded with the current targets; `offers`, `override_from_field`, `driver_filter` and `OverrideError` in place of `parse_override`; docs of the prefix match, of the layers computed again, and of naming `ucr_integration`
- [x] 1.5 Unit tests: reading and writing a filter; the merge (a default level, a named target, a `RUST_LOG` target kept, a more specific one kept, `mdns_sd` named and not); the kept file (a level of today, a filter, a broken file); the field (without and with driver targets, a custom override)
- [x] 1.6 Rustdoc of the new public items, with an example of `with_driver_targets` and `set_filter`

## 2. Texts (`locales/`)

- [x] 2.1 The two item texts in the 15 locales of the library

## 3. Standard flow (`src/setup/devices/runner.rs`, after 1)

- [x] 3.1 The log level page applies `override_from_field` and accepts only the values it offered
- [x] 3.2 `tests/device_setup.rs`: debug for the driver only from the page; a value that was not offered is refused

## 4. Guide and changelog

- [x] 4.1 `docs/book/logging.md`: the filter, the merge order with an example, the driver targets, the setup page
- [x] 4.2 `CHANGELOG.md`: the new API under Added; `parse_override` under Changed, marked BREAKING
- [x] 4.3 Gates

## Workflow follow-up

- Archive the change after its pull request has merged to `main`.
