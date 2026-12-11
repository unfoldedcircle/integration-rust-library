# Proposal

## Why

Setting up a driver is a conversation: the driver asks the user for an address, searches,
lets the user choose a device, asks for a PIN, and finishes or fails. The Integration API carries
it as a request, events with pages, and another request with the answers. The existing wrappers
hand a driver each message and let it work out where in the conversation it is, so every driver
keeps a step variable and a chain of `if` statements, builds pages as raw JSON, and handles
aborts, version differences and progress events itself. This change lets a driver write the
conversation as one asynchronous function.

## What Changes

- A setup flow is a function `async fn(SetupContext) -> Result<(), SetupError>`. Each question
  to the user is an `await`: `ctx.ask(form)`, `ctx.confirm(confirmation)`, `ctx.ask_again(form,
  message)`. Returning ends the setup, with success or with an error code and message.
- Pages are built with typed builders: `Form` with `Field`s (text, password, textarea, number,
  checkbox, dropdown, label) and `Confirmation`. The same `Form` can be the first page in the
  driver metadata.
- The library owns the protocol: it acknowledges the requests, sends the `driver_setup_change`
  events in order, sends progress events while the flow works, maps errors to what the Remote's
  API version understands, and ends the flow when the user aborts or the Remote disconnects.
- A driver without a setup flow completes a setup at once.
- Public API added: module `setup` with `SetupFlow`, `SetupContext`, `SetupError`,
  `SetupErrorKind`, `Form`, `Field`, `TextField`, `NumberField`, `DropdownField`, `Confirmation`,
  `InputValues`; `IntegrationBuilder::setup`; `DriverMetadata::with_setup_form`; `Text::to_map`
  is internal.

Not in this change: a ready-made flow for drivers with several devices (add, configure, remove,
backup and restore), planned as `device-helpers`.

## Capabilities

### New Capabilities

- `driver-setup`: the setup conversation between a user at a Remote and the driver.

### Modified Capabilities

None.

## Impact

- Integration API 0.20.0 messages: `setup_driver`, `set_driver_user_data`,
  `driver_setup_change`, `abort_driver_setup`, `result`.
- Remotes that report an API version below 0.19.0, or none: the error codes `INVALID_INPUT`,
  `ALREADY_CONFIGURED` and `NOT_SUPPORTED` would make them drop the message, so they are sent as
  `OTHER`; asking again is done by sending the page again with the message as a text on it;
  `error_message` is sent but ignored by them. Such Remotes end a setup after 60 seconds without
  an event, which the progress events prevent.
- Wire types come from `uc_api` (`SetupDriver`, `IntegrationSetup`, `DriverSetupChange`,
  `SettingsPage`, `ConfirmationPage`).
- No new dependencies.
