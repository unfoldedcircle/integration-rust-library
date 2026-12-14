## MODIFIED Requirements

### Requirement: RUST_LOG sets levels per target
The levels per target in `RUST_LOG`, such as `mdns_sd=trace` in `RUST_LOG=debug,mdns_sd=trace`,
SHALL apply in addition to the default level, also when the level is changed or overridden while
the driver runs. A `RUST_LOG` that cannot be read SHALL be ignored with a warning.

#### Scenario: A chatty library
- **WHEN** a driver starts with `RUST_LOG=debug,noisy=info`
- **THEN** it logs at debug, and the records of `noisy` only from info

#### Scenario: The level changes while the driver runs
- **WHEN** the driver started with `RUST_LOG=debug,noisy=info` and the user sets the level to trace
- **THEN** it logs at trace, and the records of `noisy` still only from info

#### Scenario: A value that cannot be read
- **WHEN** a driver starts with `RUST_LOG=debug,noisy=loud`
- **THEN** it logs a warning and uses the level it has without `RUST_LOG`

## ADDED Requirements

### Requirement: The mDNS crate logs at most at info by default
The log output SHALL let the records of `mdns_sd` through only from info, whatever the level of
the driver and also when it is changed or overridden while the driver runs, unless `RUST_LOG`
has a level for `mdns_sd`; then that level SHALL apply.

#### Scenario: A driver at debug
- **WHEN** a driver logs at debug without `RUST_LOG`
- **THEN** its own debug records are written, and the records of `mdns_sd` only from info

#### Scenario: The records of mdns_sd are needed
- **WHEN** a driver starts with `RUST_LOG=info,mdns_sd=debug`
- **THEN** the records of `mdns_sd` are written from debug
