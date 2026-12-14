# Design

## Context

Current State Analysis at commit `eda36ff` (`main`), paths relative to `crates/ucr-integration/`:

- `filter` (`src/logging.rs`) builds the filter of the output from the level and the levels per
  target of `RUST_LOG`; `LogHandle` keeps those levels per target for `set_level`. Without
  `RUST_LOG`, every target logs at the level of the driver.
- `mdns_sd` logs through the `log` facade with targets such as `mdns_sd::service_daemon`; its
  debug records come many times a second.

## Goals / Non-Goals

**Goals:** no `mdns_sd` flooding at debug and trace without any setting; a way to see its records
when needed.

**Non-Goals:** quiet levels for a driver's own output; a public list of quiet targets.

## Decisions

- **A list of quiet targets in `logging`**, `mdns_sd` at info, added to the levels per target in
  `filter` unless `RUST_LOG` names the same target. Because they are part of the levels per
  target, a changed or overridden level keeps them. Alternatives: a public builder option (no
  need yet), or leaving it to `RUST_LOG` (cannot be set on the Remote).
- **Only the exact target counts as named.** A more specific entry in `RUST_LOG`, such as
  `mdns_sd::service_daemon=debug`, wins for its records anyway, since the most specific target
  matches.

## Risks / Trade-offs

- [An `mdns_sd` problem needs its debug records] → `RUST_LOG=mdns_sd=debug`, documented.
