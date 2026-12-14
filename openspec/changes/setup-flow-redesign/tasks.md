# Tasks

Phases 2 and 3 are independent of each other and file-disjoint; phase 4 needs both; phase 5
needs phase 4.

## 1. Dependency

- [x] 1.1 `Cargo.toml` (workspace) and `crates/ucr-integration/Cargo.toml`: `rust-fsm = { version = "0.8", default-features = false, features = ["std"] }`; check that `cargo +1.92.0 check --lib` builds

## 2. Page primitives (`src/setup/form.rs`, `src/setup/mod.rs`, `src/engine/core.rs`)

- [x] 2.1 `Confirmation::error(message)`; the engine sends the error of a confirmation as `INVALID_INPUT` for API 0.19+, below that as text at the top of the page (D6)
- [x] 2.2 `Form::id` and `Confirmation::id`, kept for the log (D7)
- [x] 2.3 `SetupContext::wait_for(page, work)` (D5)
- [x] 2.4 Tests with the Remote simulator: a confirmation with an error on API 0.20 and 0.18; `wait_for` moves on by itself, a confirmation that comes too early is answered with 200, an abort drops the work
- [x] 2.5 Rustdoc with compiled examples for the new items

## 3. The frame (`src/setup/devices/frame.rs`, new)

- [x] 3.1 `Step`, `Event`, `MenuChoice`, `Output` and the `StateMachineImpl` as in D2
- [x] 3.2 Unit tests:
  - a first setup with two settings pages and a rejected page;
  - configure from the menu, through the device page;
  - nothing found goes back to the search;
  - `select_many` pairs the next device;
  - own action with and without a change;
  - refused events: an event out of place, a settings page backwards

## 4. Driver API and runner (`src/setup/devices/`, replaces `src/setup/devices.rs`)

- [x] 4.1 `DeviceSetup` as in D3; `Search`, `SetupUi`, `MenuAction`; builder options of `DeviceSetupFlow`
- [x] 4.2 The runner: drives the frame, shows the library pages with their ids, calls the driver under the abort signal, logs every step, stores in `Store` only (D2, D7, D11)
- [x] 4.3 Settings pages: build, skip, apply, show again on invalid input; `configure` in the menu (D9)
- [x] 4.4 Menu: own actions with refused ids; `single_device` (D10)
- [x] 4.5 `select_many`: a checkbox per device, pair and configure each, one write (D10)
- [x] 4.6 Nothing found or a rejected address shows the search page again; without a search page, not found (D8)
- [x] 4.7 `tests/device_setup.rs`: port the 21 tests; one test per scenario of the `device-setup` delta
- [x] 4.8 Rustdoc of the trait and the flow: which methods are library pages, declared pages and conversations, with a compiled example
- [x] 4.9 The menu has the actions only, `configure` or `add` selected; `Step::Device` asks for the device of `configure`, `remove` and own actions for a device, skipped with one device; a dropdown is sent with its first item when none is selected (D10)
- [x] 4.10 `with_expert_options`: the checkbox `expert` on the first page and in the menu; `SettingsContext` for `settings_form`; `SetupUi::expert`, `Search::expert`; the log level as the menu action `log_level` (`Step::LogLevel`) (D10)
- [x] 4.11 No setup timeout by default: `IntegrationBuilder::setup_timeout` and `UC_SETUP_TIMEOUT` set one

## 5. Example, docs and gates

- [x] 5.1 `examples/devices.rs` on the new API: pairing with `wait_for`, two settings pages, an own action
- [x] 5.2 `docs/porting.md:105-107`
- [x] 5.3 `CHANGELOG.md` under `### Changed` (**BREAKING**) and `### Added`
- [x] 5.4 Gates: fmt; clippy and tests with default, `--no-default-features` and `--all-features`; `cargo +1.92.0 check --lib`; docs; `openspec validate --changes --strict`
- [ ] 5.5 Manual run of `examples/devices.rs` against a Remote and its web configurator
- [x] 5.6 Examples `setup_tv`, `setup_media`, `setup_hub` and `setup_receiver` (ports 9101–9104), each with its catalogs in `examples/locales/<example>`, together showing every option of `DeviceSetupFlow`, every method of `DeviceSetup`, the methods of `SetupUi` but `discovery`, and `MenuAction`; `examples/setup.rs` shows `SetupContext::wait_for`
- [x] 5.7 The guide `docs/guide/setup-flow.md`: how a setup runs, the standard flow and an own flow, a walk through the examples, a table of feature and example, and the reference; linked from `README.md` and `docs/porting.md`

## Workflow follow-up

- Archive the change after its pull request has merged to `main`.
