# Spec Delta

## ADDED Requirements

### Requirement: A setup page can offer the log level
The driver code SHALL be able to get a field for a setup page that lists the log levels with
the current one selected, and to turn the value the user chose into a level.

#### Scenario: The user chooses debug
- **WHEN** a setup page shows the field while the level is info, and the user chooses `debug`
- **THEN** info was selected at first, and the answer converts to the debug level

#### Scenario: A value that is no level
- **WHEN** the answer has a value that is not the name of a level
- **THEN** the conversion fails with an error that names the field
