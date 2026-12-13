# Proposal

## Why

Three points of issue #21 about command parameters and error answers:

- The Remote's editor offers `repeat` 0 besides 1 for "send once". The remote entity takes 0 as
  1 and runs a value over its limit at the limit (#63, #68); the IR emitter answered 0 with 400
  and a value over its limit too. The same value from the same editor worked on one entity and
  failed on the other.
- The remote entity's comment says a value over the limit still runs, but a very large one
  (above the range of an integer, or written as a float such as `1e15`) got 400.
- A handler failure was answered with the error code `SERVER_ERROR`; the UC API model
  (`uc_api`) uses `INTERNAL_ERROR` for 500.

## What Changes

- `Params::at_most`: a whole number of at least 0, taken as the limit with a warning when it is
  larger, however large. The remote entity uses it for `repeat`, `delay` and `hold`, the IR
  emitter for `repeat`, which also takes 0 as 1.
- `CommandError::Failed` has the error code `INTERNAL_ERROR`.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `entity-kinds`: the IR emitter's repeat count; values far over a limit.
- `entity-commands`: the error code of a handler failure.

## Impact

- Integration API: the error code of 500 answers changes; the status code stays.
- No new crates, no public API change.
