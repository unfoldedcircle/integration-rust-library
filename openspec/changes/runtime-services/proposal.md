# Proposal

## Why

A driver that runs on the Remote is started by the Remote with its settings in environment
variables, may write only to two directories, logs to the systemd journal, and is found by
Remotes on the network through mDNS. The existing drivers each implement these four things
around their integration code. Without them a driver built with this library cannot be installed
on a Remote or be discovered.

## What Changes

- **Environment**: the address to listen on, message tracing and mDNS publishing follow the
  environment variables the Remote and the existing libraries use, unless the driver sets them
  in code.
- **Configuration store**: `ConfigStore<T>` keeps a serializable value as a JSON file in the
  configuration directory, written atomically.
- **mDNS**: the driver advertises itself as `_uc-integration._tcp` while it runs.
- **Logging**: `logging::init` sets up log output for a terminal and, under systemd, for the
  journal with priority prefixes; the level can be changed while the driver runs.
- Public API added: `config::{ConfigStore, ConfigError, config_dir, data_dir}`,
  `logging::{init, LogHandle, Level}`, `IntegrationBuilder::mdns`,
  `Integration::run_until_shutdown`, and the `Error` variant `InvalidEnvironment`.

## Capabilities

### New Capabilities

- `environment-settings`: which environment variables configure a driver and how they rank
  against settings in code.
- `config-store`: keeping the driver's configuration on disk.
- `mdns-advertisement`: how Remotes find the driver on the network.
- `logging`: log output for a terminal and for the systemd journal.

### Modified Capabilities

None.

## Impact

- Integration API: no messages. The mDNS service and its TXT record follow
  `doc/integration-driver/driver-advertisement.md`.
- New dependencies of `ucr-integration`, approved with the architecture plan: `mdns-sd`
  (MIT OR Apache-2.0) behind the default feature `mdns`; `tracing-subscriber` (MIT) behind the
  default feature `logging` (it was a development dependency). `tokio` gains the feature
  `signal` for `run_until_shutdown`; files are written with `std` in `spawn_blocking`, so its
  `fs` feature is not needed.
- `--no-default-features` builds the library without mDNS and without the logging setup.
- Behaviour change for drivers built on the earlier changes: `bind` now reads the environment.
  A driver that calls `listen` or `message_tracing` is not affected.
