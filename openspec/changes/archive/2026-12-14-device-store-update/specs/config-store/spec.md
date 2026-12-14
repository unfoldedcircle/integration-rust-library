## ADDED Requirements

### Requirement: A value that cannot be stored says why
When a value cannot be written as JSON, storing SHALL fail with an error that names the file
and the reason, and SHALL leave the file as it was.

#### Scenario: A map with keys that are not texts
- **WHEN** a driver stores a map whose keys are pairs of numbers
- **THEN** storing fails with an error that says that a key must be a string, and no file is written
