# Design

## Context

Current State Analysis, measured at commit `637a4e2` (`main`), paths relative to
`crates/ucr-integration/`:

- `Params::integer` (`src/entity/params.rs:32-48`) answers 400 for a value out of its range, and
  for one beyond `i64` or a float of 1e15 or more.
- The remote entity (`src/entity/remote.rs:207-227`) reads `repeat`, `delay` and `hold` with
  `integer(name, 0..=i64::MAX)` and lowers them to the limit; the IR emitter
  (`src/entity/ir_emitter.rs:155`) reads `repeat` with `integer("repeat", 1..=1000)`.
- `CommandError::code` maps `Failed` to `SERVER_ERROR` (`src/entity/mod.rs:263`).

## Goals / Non-Goals

**Goals:** the same rules for a repeat count on both entity kinds; no 400 for a value that is
only too large.

**Non-Goals:** other error codes or texts; the messages are for developers and are not shown to
users.

## Decisions

### One reader for values with a limit

`Params::at_most(name, max)` accepts any whole, finite number of at least 0 (a float without a
fraction counts as whole) and returns the value, or `max` with a warning when it is larger. A
negative number, a fraction or another type is still 400: that is not a value with a limit but
a wrong one. Comparing as a float is exact here, since the limits are far below 2^53.

### The IR emitter uses the remote entity's limit

The IR emitter gets the remote entity's rules and limit: 0 is 1, and a count over 100 runs as
100. The Remote limits it as well; this is a safety net in the driver.

### `INTERNAL_ERROR`

The error code that `uc_api` writes for 500; the status code stays 500.

## Verification

Unit tests: `at_most` with values up to, at and over the limit, `u64::MAX`, `1e15`, and
invalid ones; the remote entity with values beyond `i64` and floats; the IR emitter with 0, the
limit and over it; the error code.
