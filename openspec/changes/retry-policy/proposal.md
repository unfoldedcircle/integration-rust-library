# Proposal

## Why

#169: the `Supervisor` decides when to try a connection again, with private constants and a
private `delay` function in `supervisor.rs`. A driver that runs its own connection state machine on
the lifecycle of a device, without the `Supervisor`, has to copy the numbers and the formula and
keep its copy in step by hand; its devices retry differently once the library changes its policy.

## What Changes

- `supervisor::RetryPolicy`, to read: `Default` with the supervisor's numbers; getters `initial`,
  `max`, `min_gap`, `stable_after`, `jitter`; `delay(failed, sample)` and `is_stable(uptime)`.
  No I/O.
- The `Supervisor` keeps its settings in a `RetryPolicy` and computes with it. Its setters
  `backoff` and `stable_after` are unchanged; no new setter.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `connection-supervisor`: the retry policy can be read.

## Impact

- API: additive, the type `RetryPolicy`.
- Code: `supervisor.rs`.
- Docs: the devices chapter of the book, CHANGELOG.
