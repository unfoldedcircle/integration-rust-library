## MODIFIED Requirements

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

### Requirement: The journal priorities are the same in both forms
A record SHALL have the same priority whether it is sent to the journal directly or written
as a line with a prefix: 3 for an error, 4 for a warning, 5 for info, 6 for debug and trace.

#### Scenario: An info record
- **WHEN** an info record is sent to the journal directly
- **THEN** its priority is 5
