# Proposal

## Why

Feedback in #22 (15 Dec), found on a real Remote: with one configured device, `remove` in the menu
of the standard flow deletes the device at once, without a page. A user who picks the wrong entry
loses the pairing.

## What Changes

- `remove` shows the device page also when one device is configured; the device is removed only
  after the user confirms the page. `configure` and own actions still skip the page for one device.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `device-setup`: the device page of a removal.

## Impact

- One more page when the only device is removed.
