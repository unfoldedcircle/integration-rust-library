## MODIFIED Requirements

### Requirement: The log level is set at start and can be changed while running
The default log level SHALL be the level in `RUST_LOG`, or else the one given in code, or else
the one in `UC_LOG_LEVEL` (`trace`, `debug`, `info`, `warn`, `error`), or else info. A level the user chose as an
override SHALL be used instead of the default. A driver SHALL be able to change the level
while it runs.

#### Scenario: Debug from the setup
- **WHEN** a driver raises the level to debug while it runs
- **THEN** debug lines are logged from then on

## ADDED Requirements

### Requirement: RUST_LOG sets levels per target
The levels per target in `RUST_LOG`, such as `mdns_sd=info` in `RUST_LOG=debug,mdns_sd=info`,
SHALL apply in addition to the default level, also when the level is changed or overridden while
the driver runs. A `RUST_LOG` that cannot be read SHALL be ignored with a warning.

#### Scenario: A chatty library
- **WHEN** a driver starts with `RUST_LOG=debug,mdns_sd=info`
- **THEN** it logs at debug, and the records of `mdns_sd` only from info

#### Scenario: The level changes while the driver runs
- **WHEN** the driver started with `RUST_LOG=debug,mdns_sd=info` and the user sets the level to trace
- **THEN** it logs at trace, and the records of `mdns_sd` still only from info

#### Scenario: A value that cannot be read
- **WHEN** a driver starts with `RUST_LOG=debug,mdns_sd=loud`
- **THEN** it logs a warning and uses the level it has without `RUST_LOG`
