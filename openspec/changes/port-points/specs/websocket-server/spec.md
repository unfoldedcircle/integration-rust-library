## ADDED Requirements

### Requirement: A stop signal during the start is kept
A driver SHALL be able to catch the stop signals, Ctrl-C and on Unix SIGTERM, before it starts
to serve, and a signal caught then SHALL shut the driver down as soon as it serves, as one that
comes later does.

#### Scenario: SIGTERM while the driver loads its configuration
- **WHEN** the driver catches the signals first in `main` and gets SIGTERM before it serves
- **THEN** the driver shuts down cleanly once it serves, and the process is not ended by the signal
