# Design

## Context

Current State Analysis, measured at commit `4ae55ff` (`main`), paths relative to
`crates/ucr-integration/`:

- The filter of the output is a reloadable `LevelFilter` (`src/logging.rs:345`, and `:322`
  for the journal); `LogHandle::set_level` replaces it (`:150-153`).
- `init` reads `UC_LOG_LEVEL` (`:271-278`); `RUST_LOG` is read nowhere.

## Goals / Non-Goals

**Goals:** `RUST_LOG` with a level and levels per target, as developers use it.

**Non-Goals:** the span and field filters of `EnvFilter`, which need the feature `env-filter`
and its dependencies.

## Decisions

### `Targets` instead of `EnvFilter`

`tracing_subscriber::filter::Targets` reads `level,target=level,…` and is a layer, with the
features in use. `EnvFilter` would also read span and field filters, at the cost of a feature
with more dependencies; drivers set levels per crate, not per span.

### `RUST_LOG` first

Its level is the default level, before the level from the code: an environment variable a
developer sets for one run wins over what the code fixes, as usual for `RUST_LOG`. The Remote
does not set it, so on the Remote `UC_LOG_LEVEL` and the user's override decide as before.

### The levels per target stay

`LogHandle` keeps the targets of `RUST_LOG`; a new level replaces only the default level.

## Verification

- Unit test: `debug,noisy=warn` logs debug, hides info of `noisy`, and keeps it hidden after
  the level is raised to trace; only levels per target keep the level from the code; an unknown
  level is an error.
- Manual: the example `minimal` with `RUST_LOG=debug`, `debug,mdns_sd=info`, `info` and an
  unreadable value.
