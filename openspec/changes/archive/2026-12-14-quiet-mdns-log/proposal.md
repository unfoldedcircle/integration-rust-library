# Proposal

## Why

The mDNS crate `mdns_sd` floods the log at debug and trace. A driver that logs at debug, such as
the example `setup` (`init_with_level(Level::Debug)`), or one whose user chose debug in its setup,
filled the log with `mdns_sd` records unless `RUST_LOG` limited them. Users cannot set
environment variables on the Remote, so the library has to keep it quiet by default.

## What Changes

- `logging::init` and `init_with_level` give `mdns_sd` at most info, whatever the level of the
  driver, also when the level is changed or overridden while the driver runs.
- `RUST_LOG` with a level for `mdns_sd` replaces that default, for example
  `RUST_LOG=debug,mdns_sd=trace` to see its records.
- The rustdoc of the module `logging` and of `init` say so.
- The examples `minimal`, `setup` and `switch` no longer force debug: they log at info by default
  through `logging::init()`, as the other examples do.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `logging`: a default level for `mdns_sd`.

## Impact

- No Integration API change, no new dependencies, no change of signatures.
- A driver with its own log output instead of `logging::init` is not affected.
