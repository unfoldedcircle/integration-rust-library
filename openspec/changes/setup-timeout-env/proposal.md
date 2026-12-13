# Proposal

## Why

A driver that sets its own setup timeout in code loses `UC_SETUP_TIMEOUT`: the value from the
code wins, so the variable can no longer lengthen or shorten a setup. A driver of the community
wants one hour as its default and the variable to change it (issue #22); today it has to read
the variable itself.

## What Changes

- `UC_SETUP_TIMEOUT` overrides the setup timeout from `IntegrationBuilder::setup_timeout`, which
  becomes the default instead of 5 minutes.
- The rustdoc of `setup_timeout` says so.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `environment-settings`: the setup timeout of the environment wins over the one of the code.

## Impact

- Behaviour change for a driver that sets a setup timeout and runs with `UC_SETUP_TIMEOUT`
  set: the variable now applies. The Remote does not set the variable, so on a Remote nothing
  changes unless the user's installation sets it.
- No new crates, no API change.
