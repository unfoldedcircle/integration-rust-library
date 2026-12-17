# Design

## Context

`supervisor.rs` has the constants `INITIAL_DELAY`, `MIN_GAP`, `MAX_DELAY`, `STABLE_AFTER` and
`JITTER`, the private `delay(failed, initial, max, jitter)`, and a `Supervisor` with the fields
`initial_delay`, `max_delay` and `stable_after`, set by `backoff` and `stable_after`.

## Goals / Non-Goals

**Goals:** a driver without a supervisor reads the policy and computes its delays with it, and
the library has one place for the numbers and the formula.

**Non-Goals:** a policy a driver sets. The issue suggested `Supervisor::retry_policy(policy)` in
place of the setters; the maintainers decided the type is only to read. A random source: the
caller gives `sample`, so the result can be tested.

## Decisions

- **Private fields with getters, no constructor but `Default`.** The type is read-only: a driver
  cannot build a policy of its own numbers and mistake it for the library's. `backoff` and
  `stable_after` change the supervisor's own copy.
- **`delay(failed, sample)` is the former private function**, with `sample` clamped to
  `0.0..=1.0`; the tests of the delays now run on the public type. `min_gap` is read by the
  supervisor from its policy as well.

## Risks / Trade-offs

- A driver that copies the numbers out of the getters is still out of step after an update; the
  rustdoc and the book tell it to call `default()` at run time.
