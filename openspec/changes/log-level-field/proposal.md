# Proposal

## Why

A user cannot set the environment variable `UC_LOG_LEVEL` for a driver that runs on the
Remote. `LogHandle::set_level` exists so that a driver offers the level in its setup, but
each driver then writes the list of levels, the dropdown and the conversion of the answer.

## What Changes

- `Level` can be written as and read from its name (`Display`, `FromStr`), so the answer of
  a setup page converts with `InputValues::parse`.
- `LogHandle::level_field` returns the dropdown for a setup page, with the current level
  selected.

Not in this change: keeping the chosen level over a restart of the driver, which is a value
in the configuration of the driver like any other.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `logging`: a setup page can offer the log level.

## Impact

- Integration API: no messages. No new crates. Additive, feature `logging`.
