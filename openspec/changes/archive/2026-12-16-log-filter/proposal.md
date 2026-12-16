## Why

`LogHandle::set_level(Debug)` turns on debug for every crate, the WebSocket and HTTP crates
included. A debug log a user sends is then mostly their lines, and the driver's own lines are hard
to find. `RUST_LOG` sets levels per target, but only at start, and a user can't set it for a
driver that runs on the Remote. Requested in #152, raised in #34.

## What Changes

- **A filter in the syntax of `RUST_LOG`** (`logging::Filter`): a default level and
  `target=level` entries, read as `RUST_LOG` is read today. A level is a filter too.
- **Set it while the driver runs** (`LogHandle::set_filter`), or **override the default with it**
  (`LogHandle::override_filter`), kept in the configuration directory as the level override is
  today. `set_level` and `override_level` stay, as a filter of one level.
- **The levels per target merge by target:** the built-in levels (`mdns_sd` at info), then
  `RUST_LOG`, then the filter of the driver. A later source replaces the default level, and the
  level of a target it names; the levels of the targets it doesn't name stay.
- **The driver's own targets** (`LogHandle::with_driver_targets`): the override field, and with
  it the log level page of the standard flow, offers "Debug for this driver only" and "Trace for
  this driver only", which set debug or trace for those targets and keep the default for the rest.
- **The kept override stays in `log_level.json`,** as the text of the filter. A file of today
  holds a level name, which is a filter, so it is read unchanged.
- **BREAKING (no release yet):** `logging::parse_override` is removed; `LogHandle::offers` and
  `override_from_field` check and apply a value of the override field.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `logging`: a filter of levels per target, set while the driver runs or kept as an override,
  merged with `RUST_LOG` by target; the override field offers the driver's own targets.

## Impact

- `crates/ucr-integration/src/logging.rs`, the log level page of the standard flow
  (`src/setup/devices/runner.rs`), the 15 locales (two texts), `docs/book/logging.md`,
  `CHANGELOG.md`.
- Integration API: none; the change is local to the driver.
- Dependencies: none new. `tracing-subscriber`'s `Targets` reads and applies the filter, as for
  `RUST_LOG` today.
- Builds on #153, which leaves out the empty entries of `RUST_LOG`; the filter reads its text the
  same way.
