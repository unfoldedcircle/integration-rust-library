# config-store Specification

## Purpose

Keeps the configuration of a driver, such as its devices and credentials, across restarts, in a
way that a crash or power loss cannot corrupt.

## Requirements

### Requirement: A value is stored as a JSON file
A driver SHALL be able to store a serializable value under a file name in the configuration
directory and load it again as the same value. Loading SHALL return nothing when the file does
not exist, and an error that names the file when it cannot be read or is not a value of the
expected type.

#### Scenario: Store and load
- **WHEN** a driver stores a value and loads it again, also after a restart
- **THEN** the loaded value equals the stored one

#### Scenario: Nothing stored yet
- **WHEN** a driver loads a value that was never stored
- **THEN** it gets nothing, and no error

#### Scenario: A file of another shape
- **WHEN** the file contains JSON that is not a value of the expected type
- **THEN** loading fails with an error that names the file

### Requirement: Storing never leaves a damaged file
Storing SHALL replace the file as a whole: at any moment the file SHALL contain either the
previous value or the new one, also when the driver is stopped while it stores.

#### Scenario: Storing is interrupted
- **WHEN** the driver is stopped after the new content was written but before the file was replaced
- **THEN** loading returns the previous value

### Requirement: A stored value can be removed
A driver SHALL be able to remove a stored value. Removing a value that does not exist SHALL
succeed.

#### Scenario: Reset
- **WHEN** a driver removes its stored value and loads it
- **THEN** it gets nothing

### Requirement: A value that cannot be stored says why
When a value cannot be written as JSON, storing SHALL fail with an error that names the file
and the reason, and SHALL leave the file as it was.

#### Scenario: A map with keys that are not texts
- **WHEN** a driver stores a map whose keys are pairs of numbers
- **THEN** storing fails with an error that says that a key must be a string, and no file is written
