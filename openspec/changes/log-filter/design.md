# Design

## Context

Current State Analysis at commit `daa6369` (`main`), paths relative to `crates/ucr-integration/`:

- `src/logging.rs:134-144`: `LogHandle` holds a `reload::Handle<Targets, Registry>`, the levels
  per target of `RUST_LOG` (`targets`), the default level and the override (`Option<Level>`).
- `src/logging.rs:170-175`: `set_level` reloads `targets.with_default(level)`: the levels per
  target of `RUST_LOG` stay, only the default level changes.
- `src/logging.rs:210-221`: `override_level` sets the level and writes its name as a JSON string to
  `log_level.json` in the configuration directory (`:49`), or removes the file.
- `src/logging.rs:248-272`: `override_field` lists `default` and the five levels;
  `parse_override` turns a value into `Option<Level>`.
- `src/logging.rs:311-354`: `init_with_level` reads `RUST_LOG` as `Targets` and the kept level
  (`stored_level`, a file that is not a level is ignored with a warning).
- `src/logging.rs:53`, `:358-371`: the built-in level `mdns_sd=info` (`QUIET_TARGETS`) is added
  unless `RUST_LOG` names `mdns_sd`.
- `src/setup/devices/runner.rs:710-738`: the log level page of the standard flow shows
  `override_field` and applies `parse_override` with `override_level`.
- #153 (open) leaves out the empty entries of `RUST_LOG` (`parse_filter`), which `Targets` reads as
  level error.

## Goals / Non-Goals

**Goals:**

- A developer or a user turns on debug for the driver's code while it runs, without the lines of
  every other crate.
- One syntax: `RUST_LOG`'s, as the library reads it.
- Kept overrides of today stay valid.

**Non-Goals:**

- The span and field filters of `EnvFilter`; `RUST_LOG` doesn't support them either.
- A free text field for a filter on the setup page: the page offers fixed choices.
- Per-target levels for the `journald` output that differ from the line output; both use the
  one filter.

## Decisions

- **The filter is `RUST_LOG`'s syntax.** `Filter::from_str` reads a level and `target=level`
  entries separated by commas, leaving out empty entries, as `init` reads `RUST_LOG`. A word that
  `Level` reads, such as `WARNING`, is that level, so a level kept by hand is read as today;
  `Targets` alone would take it as a target. `Display` writes the default level first and the
  targets by name, a canonical form that reads the same, so a kept override matches its item.
- **A new filter replaces the one set before.** The driver's filter is one source; setting it
  again, or `set_level`, starts from the levels without a filter. Alternatives: a list of targets with
  one level (`set_level_for(level, targets)`); rejected, a second notation for the same thing, and
  it can't say "the driver at debug, a chatty part of it at info".
- **The sources merge by target.** From lowest to highest: the built-in levels (`mdns_sd=info`),
  `RUST_LOG`, the filter of the driver (set or overridden). A higher source with a default level
  replaces the default level; each target it names replaces the level of the same target; the
  targets it doesn't name keep their levels. This is what `set_level` does today for a filter of
  one level, so `set_level` and `override_level` keep their behaviour. Alternatives: the filter of
  the driver replaces everything (rejected: a developer's `RUST_LOG=…,mdns_sd=debug` would be lost
  at the first change of the level, which `set_level` keeps today); `RUST_LOG` wins over the
  driver (rejected: the user's choice in the setup would do nothing on a developer's machine).
  Targets match by prefix and the longest match wins, as in `Targets`: a `RUST_LOG` entry
  `my_driver::net=trace` still applies under a filter `my_driver=debug`. A target matches by the
  start of the text, so `my_driver` also covers a crate `my_driver_utils`. The docs say both.
  The levels are computed again from the layers at each change; nothing of an earlier filter of
  the driver stays. `set_filter` lasts until the driver ends; a kept override applies again at
  the next start.
- **The kept override is the text of the filter,** in the same file `log_level.json`, as a JSON
  string. A level name is a filter, so the files of today are read unchanged and an override of a
  level writes what it writes today. An older version of the library that reads a filter it
  doesn't know ignores it with a warning, as it does for any file that is not a level. A choice
  of the driver items is kept as `driver:debug` or `driver:trace` (review of #155): kept as the
  filter of the targets, it would no longer match its item, and miss a target, when a later
  version of the driver adds one. It is expanded with the driver's targets when they are named.
  A text is a driver item only when `driver:` is followed by a level, so `driver::net=debug`
  stays a filter of a crate `driver`. A filter without levels, such as `driver_filter` without
  targets, is no override, so nothing is kept that can't be read again; a property test checks
  that the kept text of every choice reads as the same choice. The targets are shared by the
  clones of the handle, as the choice is, so a clone made before `with_driver_targets` knows
  them (second review of #155).
- **The driver names its own targets** with `LogHandle::with_driver_targets`. The library cannot
  know the driver's crate name (`module_path!` in the library names the library). Without them,
  the override field is as today. With them, it adds two items after the levels: "Debug for this
  driver only" and "Trace for this driver only", with the values `driver:debug` and
  `driver:trace`: the driver's targets at that level, without a default level, so the default
  stays. The labels come from the library's catalog, in all its languages. `ucr_integration` is
  not added by itself, but the rustdoc, the guide and the example name it with the reason: the
  library's lines are often the ones a bug report needs.
- **The handle checks and applies a value of its field.** `offers(value)` says whether the field
  has the value; `override_from_field(value)` applies and keeps it, and refuses one the field
  doesn't offer. A driver with a page of its own uses the same check as the standard flow, and
  `driver_filter(level)` gives the filter of the driver items, for a driver that moves a setting
  of its own to it (review of #155). They replace `parse_override`, which accepted any filter. An
  override that is no item, set in code with `override_filter`, is listed as one more item with
  its text and selected, so the page shows what is in force.
- **The log level page of the standard flow takes the new items from the field,** with no option
  of its own: a driver that calls `with_driver_targets` gets them in the setup, too.

## API

```rust
/// Log levels in the syntax of `RUST_LOG`: a default level and `target=level` entries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Filter { /* default: Option<LevelFilter>, targets: Vec<(String, LevelFilter)> */ }

impl FromStr for Filter { type Err = UnknownFilter; }   // the error says what can't be read
impl fmt::Display for Filter { /* `info,my_driver=debug` */ }
impl From<Level> for Filter {}
impl Filter {
    pub fn level(&self) -> Option<Level>;               // the default level, if it has one
}

impl LogHandle {
    #[must_use]
    pub fn with_driver_targets<I, S>(self, targets: I) -> Self
    where I: IntoIterator<Item = S>, S: Into<String>;
    pub fn driver_filter(&self, level: Level) -> Filter;
    pub fn set_filter(&self, filter: &Filter);
    pub async fn override_filter(&self, filter: Option<Filter>) -> Result<(), ConfigError>;
    pub fn overridden_filter(&self) -> Option<Filter>;
    pub fn offers(&self, value: &str) -> bool;
    pub async fn override_from_field(&self, value: &str) -> Result<(), OverrideError>;
    // `set_level`, `override_level`, `overridden_level` (the override's default level, if it is
    // a plain level), `level`, `default_level`, `level_field`, `override_field`: as today.
}

#[non_exhaustive]
pub enum OverrideError { NotOffered, NotKept(ConfigError) }
// `parse_override` is removed (BREAKING).
```

```rust
let log = ucr_integration::logging::init()
    .with_driver_targets([env!("CARGO_CRATE_NAME"), "ucr_integration"]);
log.set_filter(&"info,my_driver=debug".parse()?);
let flow = DeviceSetupFlow::new(setup, devices).with_log_level(log); // page offers "Debug for this driver only"
```

Breaking: `parse_override` is removed, on `main` only; no release has it. `UnknownLevel`
stays for `Level::from_str`.

## Bounds

None new. The filter text comes from code or from a dropdown value the flow offered; the
WebSocket message size limits a value the Remote sends.

## Risks / Trade-offs

Failure Mode Analysis (the change writes to the configuration directory):

- [The kept file holds a filter this version can't read, or is broken] → ignored with a warning,
  the default level applies, as today for a file that is not a level.
- [A downgrade to a version that knows only levels] → that version ignores a filter with a
  warning and starts at the default; a level override is read as before.
- [The file can't be written] → `override_filter` returns `ConfigError`; the filter applies
  until the driver ends, as `override_level` does today.
- [A Remote sends a value the page didn't offer] → the standard flow refuses it on the page;
  `override_from_field` refuses it in an own flow too.
- [A kept `driver:debug` and a driver that names no targets] → nothing is raised; the field lists
  the kept value as its own item, so the user can set it back.
- [Trace for the driver floods the journal] → the same as trace for all today, but less; the note
  of the page says that debug and trace slow the driver down.
- [A more specific `RUST_LOG` target survives a driver filter] → documented; `RUST_LOG` is not
  set on the Remote, so it affects developers only.

## Migration Plan

Additive, except the removed `parse_override`. Kept overrides of today keep working. Verification: unit tests
of `Filter` (reading, writing, empty entries, merging by target, the built-in `mdns_sd` level), of
the override file (a level of today, a filter, a broken file), and of the override field (driver
items, a custom override); the standard flow's log level page in `tests/device_setup.rs` with the
Remote simulator (`--all-features`). The feature `logging` builds all of it; without it nothing
changes.

## Open Questions

None.
