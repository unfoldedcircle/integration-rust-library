## ADDED Requirements

### Requirement: A filter of levels per target can be set while the driver runs
A driver SHALL be able to set, while it runs, a filter in the syntax of `RUST_LOG`: a default
level and `target=level` entries, separated by commas, empty entries left out, in place of the
filter set before. Its default level, if it has one, SHALL replace the default level, and each
target it names SHALL get its level; the others SHALL keep the levels they have without a filter.
A text that cannot be read SHALL be refused.

#### Scenario: Debug for the driver only
- **WHEN** a driver at info sets the filter `my_driver=debug`
- **THEN** the debug records of `my_driver` are written, and those of other targets are not

#### Scenario: A text that is no filter
- **WHEN** a driver reads the filter `info,my_driver=loud`
- **THEN** reading fails, and the levels stay as they are

### Requirement: A filter overrides the default until it is set back
A driver SHALL be able to override the default with a filter, which SHALL take effect at once
and SHALL be kept in the configuration directory, so that the driver starts with it again. A
level SHALL be kept as it is kept today, so an override kept by an earlier version SHALL be read
unchanged. A kept filter that cannot be read SHALL be ignored with a warning.

#### Scenario: The driver at debug after a restart
- **WHEN** the user overrides the default with `my_driver=debug`, and the driver starts again
- **THEN** it writes the debug records of `my_driver`, and those of other targets only from its default level

#### Scenario: A level kept before
- **WHEN** the driver starts with the override `debug` that an earlier version kept
- **THEN** it logs at debug

### Requirement: The override field offers the driver's own targets
When the driver has named its own targets, the field for the override SHALL also offer debug and
trace for these targets only, kept as such and not as their names, with texts in the languages
of the library. An override that is none of the offered values SHALL be listed with its text and
selected. The driver SHALL be able to check and apply a value; the log level page of the
standard flow SHALL accept only the values it offered.

#### Scenario: The page of the standard flow
- **WHEN** a driver that named the target `my_driver` offers the log level, and the user chooses debug for this driver only
- **THEN** the driver writes the debug records of `my_driver` only, also after a restart

#### Scenario: A value that was not offered
- **WHEN** the answer to the log level page has the value `other_crate=trace`, which the page did not offer
- **THEN** the page is shown again with an error, and the levels stay

#### Scenario: Debug for the driver, then the default
- **WHEN** the user chooses debug for this driver only, and later the default
- **THEN** the driver's targets are back at the levels of `RUST_LOG`, the built-in ones or the default level

#### Scenario: A later version with another target
- **WHEN** the user chose debug for this driver only, and a new version of the driver names one more target
- **THEN** the new target is at debug too, and the page shows the choice selected

## MODIFIED Requirements

### Requirement: RUST_LOG sets levels per target
The levels per target in `RUST_LOG`, such as `mdns_sd=trace` in `RUST_LOG=debug,mdns_sd=trace`,
SHALL apply in addition to the default level, also when the level is changed or overridden while
the driver runs, unless a filter set by the driver names the same target. A `RUST_LOG` that
cannot be read SHALL be ignored with a warning.

#### Scenario: A chatty library
- **WHEN** a driver starts with `RUST_LOG=debug,noisy=info`
- **THEN** it logs at debug, and the records of `noisy` only from info

#### Scenario: The level changes while the driver runs
- **WHEN** the driver started with `RUST_LOG=debug,noisy=info` and the user sets the level to trace
- **THEN** it logs at trace, and the records of `noisy` still only from info

#### Scenario: A value that cannot be read
- **WHEN** a driver starts with `RUST_LOG=debug,noisy=loud`
- **THEN** it logs a warning and uses the level it has without `RUST_LOG`

#### Scenario: The driver names the same target
- **WHEN** the driver started with `RUST_LOG=debug,noisy=info` and sets the filter `noisy=trace`
- **THEN** the records of `noisy` are written from trace, and the default level stays debug

### Requirement: The mDNS crate logs at most at info by default
The log output SHALL let the records of `mdns_sd` through only from info, whatever the level of
the driver and also when it is changed or overridden while the driver runs, unless `RUST_LOG` or
a filter set by the driver has a level for `mdns_sd`; then that level SHALL apply.

#### Scenario: A driver at debug
- **WHEN** a driver logs at debug without `RUST_LOG`
- **THEN** its own debug records are written, and the records of `mdns_sd` only from info

#### Scenario: The records of mdns_sd are needed
- **WHEN** a driver starts with `RUST_LOG=info,mdns_sd=debug`
- **THEN** the records of `mdns_sd` are written from debug
