# Design

## Context

Current State Analysis, measured at commit `4441942` (`feat/setup-scaffold`), paths relative
to `crates/ucr-integration/`:

- `logging::Level` (`src/logging.rs:38`) has five levels and a private `named`
  (`src/logging.rs:63`) that reads a name for `UC_LOG_LEVEL`. `LogHandle::set_level` and
  `level` (`src/logging.rs:86`, `:92`) change and read the level while the driver runs.
- `InputValues::parse` (`src/setup/values.rs:54`) converts a value with `FromStr` and names
  the field in its error.
- `Field::dropdown` (`src/setup/form.rs:116`) and `DropdownField::selected`
  (`src/setup/form.rs:288`).

## Goals / Non-Goals

**Goals:** one line for the field and one for the answer.

**Non-Goals:** a place in the standard device setup flow; keeping the level over a restart.

## Decisions

```rust
impl std::fmt::Display for Level;      // "debug"
impl std::str::FromStr for Level;      // any case, "warning" too; Err = UnknownLevel
impl LogHandle {
    pub fn level_field(&self, id: impl Into<String>, label: impl Into<Text>) -> DropdownField;
}

// In a setup flow:
let input = ctx.ask(Form::new("Settings").field(log.level_field("log_level", "Log level"))).await?;
log.set_level(input.parse("log_level")?);
```

The items of the dropdown have the name of the level as id and as label, from the most
severe to the most detailed. The names are those of `UC_LOG_LEVEL`, not translated: they are
what the log shows.

`FromStr` replaces the private `named`. Its error is a small public type, `UnknownLevel`,
because `InputValues::parse` needs none of its content.

Alternative: a method that takes the `InputValues` and sets the level. Rejected:
`input.parse` already does the conversion, and a driver may want to store the level too.

## Risks / Trade-offs

- [The setup module is used from the logging module] → `setup` is always compiled; `logging`
  is the optional one.

## Migration Plan

Additive. Unit tests in `src/logging.rs`.

## Open Questions

None.
