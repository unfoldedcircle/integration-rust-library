# Design

## Context

Current State Analysis, measured at commit `f23c94a` (`main`), paths relative to
`crates/ucr-integration/`:

- `Core::abort_setup_of` (`src/engine/core.rs:692`) clears the setup and emits
  `Effect::AbortSetup`; `Core::setup_request` (`src/engine/core.rs:722-748`) then emits
  `Effect::StartSetup` at once. The aborted flow runs until it returns or for `ABORT_GRACE`,
  5 seconds (`src/setup/mod.rs:37`, `:318-335`), and reports `Input::SetupFinished`, which
  the core ignores because the setup is no longer current (`src/engine/core.rs:824`).
- No timer ends a setup. The rustdoc says the Remote ends one that takes too long
  (`src/setup/mod.rs:80`).
- Message tracing hides incoming `setup_data` and `input_values` (`src/protocol/trace.rs:22`),
  but not values of an outgoing page; only strings over 256 characters are cut
  (`src/protocol/trace.rs:24`).
- `Field::number` for a PIN: `src/setup/mod.rs:64`, `examples/setup.rs:42`.
- `SetupContext::aborted` exists (`src/setup/mod.rs:163`).

## Goals / Non-Goals

**Goals:** never two flows at once; a setup ends by itself; no prefilled secrets in traces.

**Non-Goals:** a secret flag per field; a delay before the next page.

## Decisions

- **The core knows which flow runs.** `Core` keeps the id of the setup whose flow has not
  reported `SetupFinished` yet. A setup started while another flow runs keeps its request
  and is started when that flow reports its end. The flow task always reports its end, at
  the latest after the grace, so the wait is bounded. Alternative: answer 503 until the old
  flow ended. Rejected: the user who just started over would see an error.
- **The timeout runs in the flow task**, which already has timers; the core reads no clock.
  When it expires the task reports `Input::SetupTimedOut`; the core sends `STOP`/`ERROR` with
  `TIMEOUT` and aborts the flow as for `abort_driver_setup`. The flow's result is ignored,
  like after an abort. The timeout counts from the start of the setup, as in existing
  drivers.
- **Default 300 seconds and `UC_SETUP_TIMEOUT`**, as existing drivers use. An invalid value
  fails the start, as the other variables do.
- **Hide every text, text area and password value of an outgoing page** instead of a flag
  per field. What a driver fills in there is the same kind of data the user sends back,
  which is hidden already; a flag would be easy to forget. Numbers, check boxes and
  drop-downs are traced, so a trace still shows what the page offered.
- **No delay before the next page.** The library sends the page after the answer to
  `set_driver_user_data`. The race one driver works around with 100 ms is in the web
  configurator: an answer of the core that repeats the page the user answered can replace a
  newer page that came first by event. It is reported to the maintainers of the web
  configurator.

## Failure-Mode Analysis

| Failure | Behaviour |
|---|---|
| An aborted flow ignores the abort | The new setup's flow starts after the 5 s grace, when the old one is dropped. |
| The Remote aborts the waiting new setup | Its request is dropped; no flow was started for it. |
| A Remote disconnects during the timeout | The setup is aborted as before; the timer of its flow ends with the flow. |
| The timeout expires while the flow returns | The core takes whichever comes first; the other is ignored because the setup is no longer current. |
| `UC_SETUP_TIMEOUT=abc` | `bind` fails with `Error::InvalidEnvironment`. |

## Risks / Trade-offs

- [A setup that legitimately takes longer than 300 s] → The driver sets a longer timeout or
  none; the Remote shows `TIMEOUT` instead of hanging.
- [Less detail in traces of setup pages] → Labels, ids and non-text fields remain.

## Migration Plan

None. Unreleased library.

## Open Questions

None.
