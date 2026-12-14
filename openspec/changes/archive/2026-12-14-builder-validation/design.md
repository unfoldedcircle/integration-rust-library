# Design

## Context

Current State Analysis, measured at commit `4a09b55` (`main`), paths relative to
`crates/ucr-integration/`:

- `DriverMetadata::check` (`src/metadata.rs:111-128`) rejects an empty version and invalid
  language keys only.
- `IrEmitter` and `VoiceAssistant` use the default `EntityKind::validate` (`src/entity/mod.rs:97`).
- `rules::command_names` (`src/entity/rules.rs:65-81`) and `ui::check_name`
  (`src/entity/ui.rs:627-639`) refuse names over 20 characters.
- The connection loop checks the idle time only on a heartbeat tick (`src/transport.rs:288-292`).
- A number field value that is not finite falls back to 0 (`src/setup/form.rs:280-286`).
- The restore checks JSON and duplicate ids only (`src/setup/devices.rs:366-378`).

## Goals / Non-Goals

**Goals:** the rules the API states are checked where the driver makes the mistake.

**Non-Goals:** `min <= max` for number and climate (not stated by the API); a fault-injection
hook to test the disconnect guard with a panic; a validation hook on `DeviceConfig`.

## Decisions

### Errors at bind and at add, as before

Metadata errors come from `bind`, entity errors from adding or redefining, as the existing
checks do: the driver's own static values, which a developer sees at the first start.

### Command names: 20 stated, 60 enforced

Names of 21 to 60 characters are taken, with one warning per entity that counts them and names
the first, so a driver with 162 long names logs one line. Over 60 is an error. The page check
of a remote entity uses the same limit for names sent with `send_cmd`.

### Release date

`YYYY-MM-DD` with a month of 1 to 12 and a day that exists in that month, leap years included:
the `date` format of the API.

### Idle close

A `sleep_until(last_received + idle_timeout)` branch in the connection loop closes at the end of
the timeout; the heartbeat tick only pings.

## Verification

- Unit tests: every metadata length at and over its limit, release dates valid and invalid;
  IR ports at and over the limits; voice channels, sample rates and profile names; command names
  of 60 and 61 characters.
- `tests/server.rs`: with a ping interval of 300 ms and a timeout of 400 ms, the close comes
  before the ping at 600 ms (fails on the old code).
- A setup number that is not finite with a range above and below 0.
- `tests/device_setup.rs`: a backup with an empty id shows the page again.
