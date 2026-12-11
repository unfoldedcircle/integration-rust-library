# Tasks

Groups 1 and 2 touch disjoint files. Group 3 depends on both, group 4 on 3.

## 1. Pages, values and errors (no I/O)

- [ ] 1.1 `src/setup/form.rs`: `Form`, `Field`, `TextField`, `NumberField`, `DropdownField`, `Confirmation` and their conversion to the `uc_api` pages; `Text::to_map`; rustdoc with doctests; unit tests compare the JSON of every field type and of a confirmation with the specification
- [ ] 1.2 `src/setup/values.rs`: `InputValues` with `get`, `text`, `parse`, `checked`, `iter` and a `Debug` that prints no values; `src/setup/error.rs`: `SetupError`, `SetupErrorKind`, `From<Error>`; unit tests
- [ ] 1.3 `src/metadata.rs`: `with_setup_form`; unit test for the `setup_data_schema` JSON

## 2. Setup in the core (no I/O)

- [ ] 2.1 `src/protocol/outgoing.rs`: `driver_setup_change` for progress, a page (with and without `INVALID_INPUT`), `STOP`/`OK` and `STOP`/`ERROR`; unit tests against the specification
- [ ] 2.2 `src/engine/core.rs`: the setup state, `setup_driver`, `set_driver_user_data`, `abort_driver_setup`, the inputs for a page, progress and the result of a flow, the effects to start, answer and abort a flow, the version gate
- [ ] 2.3 Unit tests, input → effects, for every scenario of `driver-setup` that needs no flow task: no flow; start with request data and language (of the request, of the Remote); form and answer; confirmation true and false; ask again on 0.20, 0.18 and unknown version; result ok and each error kind on new and old Remotes; progress dropped while a page is shown; abort by event, by disconnect and by a new `setup_driver`; a second Remote (503); user data without a question and of the wrong kind (400); inputs of a replaced setup ignored

## 3. Flow task and public API

- [ ] 3.1 `src/setup/mod.rs`: `SetupFlow` with the closure implementation, `SetupContext`, the flow task (panic caught, progress, grace period); unit tests with a channel in place of the engine: answer returned, abort fails the pending and later questions, panic, progress
- [ ] 3.2 `src/engine/mod.rs`: applying the setup effects (reply queue, cancellation); `src/integration.rs`: `IntegrationBuilder::setup`; re-exports; rustdoc with a compiled example

## 4. End-to-end tests, example, documentation

- [ ] 4.1 `crates/ucr-integration-testing`: a builder setting for the API version the simulator reports
- [ ] 4.2 `crates/ucr-integration/tests/setup.rs`: every scenario of `driver-setup` through the simulator
- [ ] 4.3 `crates/ucr-integration/examples/setup.rs`: a flow with a form, a loop on a wrong PIN and a confirmation; `CHANGELOG.md` entries; README list updated
- [ ] 4.4 Run the verification lines of `openspec/config.yaml` and `openspec validate --changes --strict`; all pass

## Workflow follow-up

- Archive the change after its pull request has merged to `main`.
