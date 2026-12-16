# Design

## Context

Current State Analysis at commit `86db931` (`main`), paths relative to `crates/ucr-integration/`:

- `src/logging.rs:502-508`: `Journal::format_event` writes `<3>`, `<4>`, `<6>`, `<7>`.
- `src/logging.rs:442-449`: the `journald` layer maps the levels to `Error`, `Warning`,
  `Informational`, `Debug`, the same priorities.

## Goals / Non-Goals

**Goals:** debug lines of a driver reach the log export of the Remote; info and debug lines
keep different priorities.

**Non-Goals:** the journal namespace in the runtime; an option to choose the mapping.

## Decisions

- **One higher from info on:** info 5, debug and trace 6. The mapping of the Apple TV driver,
  confirmed on a Remote. Alternatives: all at 6 or below, which loses the difference between
  info and debug; an option, which no driver asked for and which outlives the workaround.
- **No option, a marked workaround:** the comment in the code and the CHANGELOG name #160, so
  the revert is one place in each output.

## Risks / Trade-offs

- [Info lines are notices in the journal] → `journalctl -p info` still shows them; a reader who
  filters `-p notice` gets info as well. Documented in the guide.
