# Design

## Context

Current State Analysis, measured at commit `560b774` (`main`), paths relative to
`crates/ucr-integration/src/`:

- `IntegrationBuilder::heartbeat`, `max_message_size` and `command_timeout` store their values
  as given (`integration.rs`); `bind_in` does not look at them. The transport builds
  `interval_at(Instant::now() + interval, interval)`, which panics for zero
  (`transport.rs`, after `Command::Open`); `Input::Disconnected` is sent only at the normal end
  of the task.
- Climate and number options and the climate, number and sensor attributes are built with
  `Value::from(f64)`, which is `null` for NaN and infinity (`entity/climate.rs`,
  `entity/number.rs`, `entity/sensor.rs`).
- `EntityKind::validate` defaults to `Ok` (`entity/mod.rs:96`); only `Remote` and `Webview`
  override it. It runs on add and on redefine (`entity/handle.rs`).
- `DriverMetadata::validated` checks `driver_id` and `name` (`metadata.rs`); the version may be
  empty because `with_version` can set it later.
- `version_data` puts `driver_id` into `driver_version.name` (`protocol/outgoing.rs:24-32`),
  where the API has a plain string.
- `NumberField` converts with `value.round() as i32` or `as f32` (`setup/form.rs`);
  `Confirmation::image` documents 32768 characters and does not check them.
- `txt_record` builds the TXT entries; a value over 255 bytes makes `ServiceInfo::new` fail,
  which `publish` logs (`mdns.rs`).

## Goals / Non-Goals

**Goals:** the points of #32 and the driver name of #24.

**Non-Goals:** `steps` of a number setting field as a float (in `uc_api`); checks the API does not
state, such as lengths of IR port names; the idle check between heartbeat ticks.

## Decisions

- **Mistakes in code fail where the developer sees them; values sent during use do not fail the
  user.** Settings and metadata are checked at `bind`, entity definitions at add; both return
  errors the driver author sees at once. Updates, setup pages and mDNS records are produced while
  a user uses the driver: a value they cannot carry is left out, limited or cut, with a warning.
- **Only documented rules.** The entity checks use the ranges and patterns of the entity
  documentation; nothing invented.
- **A non-finite number in a definition becomes its text**, which the kind's check rejects with
  the option's name. Alternative: a separate error list in `Entity`. Rejected: one more field for
  what the existing check can see.
- **A drop guard sends `Disconnected`.** It tries to send at once and, when the engine queue is
  full, spawns a task that waits for room. The settings check removes the known panic; the guard
  covers any other.
- **The driver name is the English name, or else any**, as `Text::any` gives it, because the
  response goes out before the driver knows the Remote's language. A Remote shows the name.
- **A long TXT value is cut** at a character boundary, so that the advertisement is published.

## Failure-Mode Analysis

| Failure | Behaviour |
|---|---|
| A driver sets a heartbeat interval of zero | `bind` fails with `InvalidSetting`. |
| A connection task panics | The guard tells the engine; the session is removed. |
| The engine queue is full when a task ends | A spawned task delivers `Disconnected` when there is room. |
| A driver reports NaN for a sensor | The value is left out with a warning; the Remote keeps the last value. |
| A setup page has an image of 40000 characters | The page is sent without the image, with a warning. |

## Risks / Trade-offs

- [Drivers that relied on unchecked values fail at `bind` or add] → Before the first release;
  the error names the value.
- [`driver_version.name` changes on the wire] → The maintainer confirmed that a Remote shows the
  name; the other libraries send it.

## Migration Plan

None.

## Open Questions

None.
