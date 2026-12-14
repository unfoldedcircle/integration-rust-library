## MODIFIED Requirements

### Requirement: Entities can belong to a device
A driver SHALL be able to add a device with an id that is unique among its devices, add
entities to it at any time, and remove it. Removing a device SHALL remove all its entities.
Adding a device whose id is in use SHALL fail with an error that names the id. A handle of a
removed device SHALL add no entities, SHALL change no connection and SHALL remove nothing, also
when a device with the same id was added since or is added while the call is on its way.

#### Scenario: Removing a device
- **WHEN** the driver removes a device with two entities
- **THEN** neither entity is listed as available anymore

#### Scenario: A device id that is in use
- **WHEN** the driver adds a second device with the id `bridge-1`
- **THEN** adding fails with an error that names `bridge-1`

#### Scenario: The handle of a removed device
- **WHEN** the driver removes the device `bridge-1`, adds a device `bridge-1` again and adds an entity with the handle of the removed device
- **THEN** adding fails with an error that names `bridge-1` as an unknown device

#### Scenario: Removing through the handle of a removed device
- **WHEN** the driver removes the device `bridge-1`, adds it again and removes it with the old handle
- **THEN** the new device and its entities stay
