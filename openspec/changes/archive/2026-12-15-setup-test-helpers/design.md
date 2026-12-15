# Design

## Context

Current State Analysis at commit `98127de` (`main`), paths relative to `crates/ucr-integration/`:

- `SetupContext::show` (`src/setup/mod.rs`) sends a page to the engine and waits for the answer
  of the Remote on a channel. `SetupUi::new`, `SetupUi::start` and `Search::new`
  (`src/setup/devices/ui.rs`) are private to the standard flow.
- `SetupContext::for_test` exists for the library's unit tests only: it answers nothing.
- `ucr-integration-testing` does not depend on `ucr-integration`: it speaks the wire protocol.

## Goals / Non-Goals

**Goals:** unit tests of `discover`, `pair`, `action` and own flows without a socket; whole setups
with the simulator without hand-written JSON per page.

**Non-Goals:** checking the texts of a page against catalogs; page ids on the wire.

## Decisions

- **The script answers inside `SetupContext::show`.** With a script, `show` records the page and
  returns the scripted answer instead of sending the page. Everything above it, `ask_again`,
  `wait_for`, the abort signal, runs as in a real setup. A `wait` answer stays pending, so the work
  of `wait_for` decides; `abort` cancels the abort token. Alternative: a task that plays the
  engine (more moving parts, and a mismatch could not fail the test with a panic in its own task).
- **A mismatch panics** in the test's task, with the page the flow showed: the test fails where
  the flow went wrong. A page after an abort fails at once, as in a real setup.
- **Feature `testing` in `ucr-integration`, not a re-export from the testing crate.** The
  library's own tests depend on `ucr-integration-testing`; if that crate depended on the library,
  the tests would see two builds of it, and a `SetupUi` of one would not fit a `DeviceSetup` of the
  other. The script is compiled with `cfg(any(test, feature = "testing"))`.
- **`SetupScript::search` instead of `Search::for_test`**, so the language, the first page and the
  enhanced options of the script apply to the search as to the UI.
- **The simulator knows a page by its English title**, since page ids are not sent; progress
  reports are passed over.

## Risks / Trade-offs

- [The feature is enabled in a release build by mistake] → it only adds types and two fields of
  `SetupContext` that stay `None`/`false`; documented as for dev-dependencies.
