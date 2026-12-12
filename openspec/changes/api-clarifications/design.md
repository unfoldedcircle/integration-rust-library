# Design

## Context

Current State Analysis, measured at commit `0a1cf51` (`main`), paths relative to
`crates/ucr-integration/src/`:

- `ClimateCommand::HvacMode(HvacMode)` (`entity/climate.rs:229`), parsed without a temperature
  (`entity/climate.rs:260-265`).
- `MAX_REPEAT` is 1000 and `MAX_MILLIS` 60000 (`entity/remote.rs:191-192`); the parser refuses
  larger values with 400 (`entity/remote.rs:205-215`), and `check_timing` refuses them in buttons
  and pages (`entity/ui.rs:695`).
- `pagination` puts the requested page size into `limit` (`media.rs:476`).

In a Remote, the command check intends `repeat` 0 to 100 and `delay` and `hold` 0 to 10000 ms
for `send_cmd` and `send_cmd_sequence`, but only refuses values over 10000. The core passes the
pagination of a driver to the UI unchanged, and the UI pages with its own page size and
`count`.

## Goals / Non-Goals

**Goals:** the four points of the proposal.

**Non-Goals:** the meaning of `repeat: 0` beyond "once", which the documentation does not state.

## Decisions

- **A struct variant for `HvacMode`.** It follows the other commands with parameters and stays
  open for more with `#[non_exhaustive]`. The temperature passes through for any mode; the
  documentation names it for `HEAT` and `COOL`.
- **Limit, don't refuse, a Remote's large values.** A Remote should not send them, but the check
  of firmware before the fix lets them through, and stored commands are not checked again; refusing would fail the user's button press every time. The driver's own
  buttons and pages are refused, so that its author sees the mistake.
- **Count the returned items.** For browsing, the children of the browsed item; for searching,
  the items.

## Failure-Mode Analysis

| Failure | Behaviour |
|---|---|
| A Remote sends `repeat: 500` | The handler gets 100; a warning is logged. |
| A driver maps a button with `repeat: 101` | Adding the entity fails. |
| A browser returns fewer items than asked for | `limit` says how many. |

## Risks / Trade-offs

- [Handlers that match `HvacMode(mode)` no longer compile] → Before the first release;
  `HvacMode { mode, .. }`.

## Migration Plan

Handlers match `ClimateCommand::HvacMode { mode, .. }`, or use `temperature`.

## Open Questions

None.
