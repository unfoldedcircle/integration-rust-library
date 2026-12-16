# logging Specification

## Purpose

Gives a driver log output that fits where it runs: readable in a terminal, and with the priority
of each line in the systemd journal on the Remote.

## Requirements

### Requirement: Log lines carry their priority under systemd
When the log setup of the library is used and the output goes to the systemd journal (the
environment variable `JOURNAL_STREAM` is set), every log line SHALL start with the priority
prefix of its level, `<3>` for error, `<4>` for warning, `<5>` for info and `<6>` for debug and
trace, as the journal of the Remote does not store priority 7, and SHALL contain neither a
timestamp nor colour codes.

#### Scenario: An error on the Remote
- **WHEN** the driver logs an error while `JOURNAL_STREAM` is set
- **THEN** the line starts with `<3>` and the journal shows it with priority `err`

#### Scenario: A debug line on the Remote
- **WHEN** the driver logs a debug line while `JOURNAL_STREAM` is set
- **THEN** the line starts with `<6>`, a priority the journal of the Remote stores

### Requirement: Log lines are readable in a terminal
When the output does not go to the journal, every log line SHALL contain a timestamp, the
level and the message.

#### Scenario: Started by hand
- **WHEN** the driver logs an info line while `JOURNAL_STREAM` is not set
- **THEN** the line contains the time and `INFO`

### Requirement: The log level is set at start and can be changed while running
The default log level SHALL be the level in `RUST_LOG`, or else the one given in code, or else
the one in `UC_LOG_LEVEL` (`trace`, `debug`, `info`, `warn`, `error`), or else info. A level the user chose as an
override SHALL be used instead of the default. A driver SHALL be able to change the level
while it runs.

#### Scenario: Debug from the setup
- **WHEN** a driver raises the level to debug while it runs
- **THEN** debug lines are logged from then on

### Requirement: Records of the log facade are included
Log records that libraries emit through the `log` facade SHALL appear in the same output with
the same format.

#### Scenario: A library that uses the log facade
- **WHEN** a dependency of the driver logs a warning through the `log` facade
- **THEN** the warning appears in the driver's log output

### Requirement: A setup page can offer the log level
The driver code SHALL be able to get a field for a setup page that lists the log levels with
the current one selected, and to turn the value the user chose into a level.

#### Scenario: The user chooses debug
- **WHEN** a setup page shows the field while the level is info, and the user chooses `debug`
- **THEN** info was selected at first, and the answer converts to the debug level

#### Scenario: A value that is no level
- **WHEN** the answer has a value that is not the name of a level
- **THEN** the conversion fails with an error that names the field

### Requirement: Records go to the journal directly when the feature is enabled
With the feature `journald`, when the standard output or the standard error of the process
is the stream that `JOURNAL_STREAM` names and the journal accepts records over its socket,
the log output SHALL send each record to the journal with its priority, its message and its
fields. In every other case the log output SHALL be the one without the feature.

#### Scenario: A service of systemd
- **WHEN** systemd runs the driver with its output connected to the journal
- **THEN** a record with a message of two lines is one entry of the journal, with the priority of its level

#### Scenario: The journal cannot be reached
- **WHEN** `JOURNAL_STREAM` names the output of the process and the socket of the journal does not answer
- **THEN** the records are written as lines with a priority prefix

#### Scenario: The output was redirected
- **WHEN** `JOURNAL_STREAM` is inherited from a parent process and the output of the process is a file
- **THEN** nothing is sent to the journal over its socket

### Requirement: The journal priorities are the same in both forms
A record SHALL have the same priority whether it is sent to the journal directly or written
as a line with a prefix: 3 for an error, 4 for a warning, 5 for info, 6 for debug and trace.

#### Scenario: An info record
- **WHEN** an info record is sent to the journal directly
- **THEN** its priority is 5

### Requirement: A chosen level overrides the default until it is set back
A driver SHALL be able to override the default level with a level the user chose. The
override SHALL take effect at once and SHALL be kept in the configuration directory, so that
the driver starts with it again, whatever `UC_LOG_LEVEL` says. Setting the override back
SHALL restore the default level and remove what was kept. A kept value that is not a level
SHALL be ignored with a warning.

#### Scenario: Debug after a restart
- **WHEN** the user overrides the level with debug, and the Remote starts the driver again with `UC_LOG_LEVEL=info`
- **THEN** the driver logs at debug

#### Scenario: Back to the default
- **WHEN** the user sets the override back
- **THEN** the driver logs at the default level, now and after the next start

### Requirement: A setup page can offer the override
The driver code SHALL be able to get a field for a setup page that lists "default", showing
the default level, and the log levels, with the current override or else "default"
selected, and to turn the value the user chose into an override or none.

#### Scenario: No override yet
- **WHEN** the field is shown while the default level is info and nothing overrides it
- **THEN** "default" is selected and its text names info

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
