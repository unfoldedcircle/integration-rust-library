## MODIFIED Requirements

### Requirement: Entities can belong to a device
A driver SHALL be able to add a device with an id that is unique among its devices, add
entities to it at any time, and remove it. Removing a device SHALL remove all its entities.
Adding a device whose id is in use SHALL fail with an error that names the id. A handle of a
removed device SHALL add no entities and SHALL change no connection, also when a device with
the same id was added since.

#### Scenario: Removing a device
- **WHEN** the driver removes a device with two entities
- **THEN** neither entity is listed as available anymore

#### Scenario: A device id that is in use
- **WHEN** the driver adds a second device with the id `bridge-1`
- **THEN** adding fails with an error that names `bridge-1`

#### Scenario: The handle of a removed device
- **WHEN** the driver removes the device `bridge-1`, adds a device `bridge-1` again and adds an entity with the handle of the removed device
- **THEN** adding fails with an error that names `bridge-1` as an unknown device

## ADDED Requirements

### Requirement: A command handler can add entities to its own device
A command handler of an entity of a device SHALL be able to add any number of entities to
that device while it runs, without waiting for its own command to finish.

#### Scenario: A rescan command
- **WHEN** the handler of a command adds 20 entities to its own device
- **THEN** all 20 are added and the command is answered before its deadline
