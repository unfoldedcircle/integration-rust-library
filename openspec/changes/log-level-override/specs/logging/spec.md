## MODIFIED Requirements

### Requirement: The log level is set at start and can be changed while running
The default log level SHALL be the one given in code, or else the one in `UC_LOG_LEVEL`
(`trace`, `debug`, `info`, `warn`, `error`), or else info. A level the user chose as an
override SHALL be used instead of the default. A driver SHALL be able to change the level
while it runs.

#### Scenario: Debug from the setup
- **WHEN** a driver raises the level to debug while it runs
- **THEN** debug lines are logged from then on

## ADDED Requirements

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
