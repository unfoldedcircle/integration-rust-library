# Tasks

## 1. Intro page and metadata

- [x] 1.1 `src/integration.rs`, `src/metadata.rs`: no default intro page; a setup flow without `setup_data_schema` is not used, with a warning; the `expert` check for the standard flow
- [x] 1.2 `src/setup/mod.rs`: replace `SetupFlow::first_page_fields` by `intro_fields`; `src/metadata.rs`: `with_setup_form` stays, its docs point to `driver.json`
- [x] 1.3 `template/package.sh` and `template/driver.json`; the examples' intro pages

## 2. Standard flow

- [x] 2.1 `frame.rs`: the steps `advanced`, `address`, `not_found`, `restore`; tests of every path
- [x] 2.2 `DeviceSetup::search_form` and `SearchContext`; `without_address_entry`; `MenuAction::advanced`; remove `with_expert_options`, `without_search_page`, `search_field`, `restore_field`
- [x] 2.3 `runner.rs`: the normal and the advanced paths, the menu, backup and restore, the page for nothing found
- [x] 2.4 Texts in the 15 locales
- [x] 2.5 `tests/device_setup.rs`, `SetupScript` and the examples
- [x] 2.6 Second review of #150: the prefix `uc.` for the library's field ids (`field_ids`), driver fields with it left out of the pre-search and choice page; `SearchContext::address_page`; `SetupScript::search` without an address and `address_search`; `intro_fields` returns a `Vec`; the testing crate example on the new pages; `first_page` renamed `intro`; the unused key `setup.devices.backup.label` removed

## 3. Guide

- [x] 3.1 `docs/book/setup/`: a chapter "The pages of a setup" with the diagrams of `design.md`, the names (intro page, library page, driver page), and what shows when
- [x] 3.2 The standard flow chapter, the reference, the porting notes for the removed methods; imaginary product names only
- [x] 3.3 CHANGELOG, gates

## Workflow follow-up

- Archive the change after its pull request has merged to `main`.
