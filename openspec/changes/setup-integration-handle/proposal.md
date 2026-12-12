# Proposal

## Why

A setup flow is registered on the `IntegrationBuilder`, before `bind` creates the
`IntegrationHandle`, so a flow cannot capture the handle. A flow that has paired a device
cannot add its entities or its device: it has to hand its result to a task of the driver
through a channel the driver builds itself. `DeviceSetupFlow` avoids it with the change
notification of its `DeviceStore`, which a plain `ConfigStore` does not have.

## What Changes

- `SetupContext::integration` returns the `IntegrationHandle` of the driver, so a flow can
  add devices and entities, and set the device state, when the setup succeeds.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `driver-setup`: a flow reaches the running driver.

## Impact

- Public API: one new method. No new crates, no change on the wire.
