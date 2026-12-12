# Proposal

## Why

The first developer who planned to move two drivers to the library reported gaps in the
setup flow (issue #22):

- After an abort, or when a Remote starts its setup over, the library starts the new flow at
  once, while the old one may run up to 5 seconds more. Two flows can then pair the same
  device or both write the configuration, against "only one setup runs at a time".
- The library has no setup timeout. Existing drivers end a setup after `UC_SETUP_TIMEOUT`
  seconds (300 by default); the library documents that the Remote does it, which is not the
  case for a flow that waits on a device.
- Values the driver fills into a page, such as a backup in a text area, are written to the
  message trace, while the values the user sends back are hidden.
- The documentation and the setup example ask for a PIN with a number field, which loses a
  leading zero.

The fifth point of the issue, `SetupContext::aborted`, is already in place.

## What Changes

- A new setup waits until the flow of the setup before it has returned, at most the 5 seconds
  an aborted flow has. The Remote gets its answer and the progress at once, as before.
- A setup ends after a timeout, 300 seconds by default: the Remote receives the error
  `TIMEOUT`, and the flow is ended as on an abort. `UC_SETUP_TIMEOUT` (seconds, `0` for none)
  and `IntegrationBuilder::setup_timeout` set it; the code wins over the environment.
- Message tracing hides the values of text, text area and password fields of an outgoing
  page.
- The documentation and the setup example ask for a PIN with a text field and a pattern.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `driver-setup`: one flow at a time includes a flow that ends after an abort; setup timeout.
- `message-tracing`: values the driver fills into a page are hidden.
- `environment-settings`: `UC_SETUP_TIMEOUT`.

## Impact

- Integration API: a setup can end with `TIMEOUT`. A new setup's first page can come up to
  5 seconds later after an abort of a flow that does not return.
- No new crates. `IntegrationBuilder::setup_timeout` is new; nothing is removed.
