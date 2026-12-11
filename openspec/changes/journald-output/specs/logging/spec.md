# Spec Delta

## ADDED Requirements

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
as a line with a prefix: 3 for an error, 4 for a warning, 6 for info, 7 for debug and trace.

#### Scenario: An info record
- **WHEN** an info record is sent to the journal directly
- **THEN** its priority is 6
