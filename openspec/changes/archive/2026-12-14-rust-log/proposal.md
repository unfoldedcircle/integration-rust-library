# Proposal

## Why

`RUST_LOG` is the usual way to set the log level of a Rust program, also per crate, and
developers expect it to work. The log output of the library ignored it: it had one level for the
whole process, from the code or `UC_LOG_LEVEL`. A chatty dependency such as the mDNS daemon
could not be turned down without turning everything down.

## What Changes

- `logging::init` and `init_with_level` read `RUST_LOG`: its level is the default level, before
  the level from the code and `UC_LOG_LEVEL`; its levels per target apply in addition and stay
  when the level changes or is overridden.
- A `RUST_LOG` that cannot be read is ignored with a warning.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `logging`.

## Impact

- No change of the public API. No new crates: `Targets` of `tracing-subscriber` with its
  features in use.
