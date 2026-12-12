## ADDED Requirements

### Requirement: A button can report an unknown state
A driver SHALL be able to report the state of a button as unknown, one of the common entity
states.

#### Scenario: Unknown
- **WHEN** a driver reports a button as unknown
- **THEN** its state attribute is `UNKNOWN`
