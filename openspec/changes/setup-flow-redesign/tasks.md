# Tasks

Phases 2 and 3 are independent of each other and file-disjoint; phase 4 needs both; phase 5
needs phase 4.

## 1. Dependency

- [ ] 1.1 `Cargo.toml` (workspace) and `crates/ucr-integration/Cargo.toml`: `rust-fsm = { version = "0.8", default-features = false, features = ["std"] }`; check that `cargo +1.92.0 check --lib` builds

## 2. Page primitives (`src/setup/form.rs`, `src/setup/mod.rs`, `src/engine/core.rs`)

- [ ] 2.1 `Confirmation::error(message)`; the engine sends the error of a confirmation as `INVALID_INPUT` for API 0.19+, below that as text at the top of the page (D6)
- [ ] 2.2 `Form::id` and `Confirmation::id`, kept for the log (D7)
- [ ] 2.3 `SetupContext::wait_for(page, work)` (D5)
- [ ] 2.4 Tests with the Remote simulator: a confirmation with an error on API 0.20 and 0.18; `wait_for` moves on by itself, a confirmation that comes too early is answered with 200, an abort drops the work
- [ ] 2.5 Rustdoc with compiled examples for the new items

## 3. The frame (`src/setup/devices/frame.rs`, new)

- [ ] 3.1 `Step`, `Event`, `MenuChoice`, `Output` and the `StateMachineImpl` as in D2
- [ ] 3.2 Unit tests:
  - a first setup with two settings pages and a rejected page;
  - configure from the menu;
  - nothing found goes back to the search;
  - `select_many` pairs the next device;
  - own action with and without a change;
  - refused events: an event out of place, a settings page backwards

## 4. Driver API and runner (`src/setup/devices/`, replaces `src/setup/devices.rs`)

- [ ] 4.1 `DeviceSetup` as in D3; `Search`, `SetupUi`, `MenuAction`; builder options of `DeviceSetupFlow`
- [ ] 4.2 The runner: drives the frame, shows the library pages with their ids, calls the driver under the abort signal, logs every step, stores in `Store` only (D2, D7, D11)
- [ ] 4.3 Settings pages: build, skip, apply, show again on invalid input; `configure` in the menu (D9)
- [ ] 4.4 Menu: own actions with refused ids; `single_device` (D10)
- [ ] 4.5 `select_many`: a checkbox per device, pair and configure each, one write (D10)
- [ ] 4.6 Nothing found or a rejected address shows the search page again; without a search page, not found (D8)
- [ ] 4.7 `tests/device_setup.rs`: port the 21 tests; one test per scenario of the `device-setup` delta
- [ ] 4.8 Rustdoc of the trait and the flow: which methods are library pages, declared pages and conversations, with a compiled example

## 5. Example, docs and gates

- [ ] 5.1 `examples/devices.rs` on the new API: pairing with `wait_for`, two settings pages, an own action
- [ ] 5.2 `docs/porting.md:105-107`
- [ ] 5.3 `CHANGELOG.md` under `### Changed` (**BREAKING**) and `### Added`
- [ ] 5.4 Gates: fmt; clippy and tests with default, `--no-default-features` and `--all-features`; `cargo +1.92.0 check --lib`; docs; `openspec validate --changes --strict`
- [ ] 5.5 Manual run of `examples/devices.rs` against a Remote and its web configurator

## Workflow follow-up

- Archive the change after its pull request has merged to `main`.
