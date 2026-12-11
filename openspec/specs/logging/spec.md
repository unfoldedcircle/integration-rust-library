# logging Specification

## Purpose

Gives a driver log output that fits where it runs: readable in a terminal, and with the priority
of each line in the systemd journal on the Remote.

## Requirements

### Requirement: Log lines carry their priority under systemd
When the log setup of the library is used and the output goes to the systemd journal (the
environment variable `JOURNAL_STREAM` is set), every log line SHALL start with the priority
prefix of its level, `<3>` for error, `<4>` for warning, `<6>` for info and `<7>` for debug and
trace, and SHALL contain neither a timestamp nor colour codes.

#### Scenario: An error on the Remote
- **WHEN** the driver logs an error while `JOURNAL_STREAM` is set
- **THEN** the line starts with `<3>` and the journal shows it with priority `err`

### Requirement: Log lines are readable in a terminal
When the output does not go to the journal, every log line SHALL contain a timestamp, the
level and the message.

#### Scenario: Started by hand
- **WHEN** the driver logs an info line while `JOURNAL_STREAM` is not set
- **THEN** the line contains the time and `INFO`

### Requirement: The log level is set at start and can be changed while running
The log level SHALL be the one given in code, or else the one in `UC_LOG_LEVEL` (`trace`,
`debug`, `info`, `warn`, `error`), or else info. A driver SHALL be able to change the level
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
