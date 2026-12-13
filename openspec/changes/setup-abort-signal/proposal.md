# Proposal

## Why

`SetupContext::aborted(&self)` cannot be awaited while another call holds `&mut ctx`, such as a
pairing that asks the user questions. `DeviceSetupFlow` works around this with a private
token; a driver with its own flow cannot (issue #22). The same issue notes that only the
private `show` says the questions are cancel safe, and that a late answer can still reach the
next page.

## What Changes

- `AbortSignal`: a cloneable handle with `aborted()` and `is_aborted()`, taken with
  `SetupContext::abort_signal()`. `SetupContext::is_aborted()` for a quick check.
- `DeviceSetupFlow` uses the public signal; the private `abort_token` is removed.
- The rustdoc of `SetupContext` gets a section on cancel safety, linked from `ask`,
  `ask_again` and `confirm`. It names the case the library cannot rule out: an answer to a
  page given up that reaches the driver after the next page was sent counts for the next
  page of the same kind, because the answer does not say which page it answers.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `driver-setup`: a flow can wait for the abort while its context is lent to another call.
- `driver-setup`: the requirement on a question the flow gave up names the late answer the
  library cannot drop.

## Impact

- Additive public API in `ucr_integration::setup`. No new crates, no wire change.
