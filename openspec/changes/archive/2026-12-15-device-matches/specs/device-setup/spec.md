## MODIFIED Requirements

### Requirement: A device is not added twice
When a device is added in a reconfiguration, the standard flow SHALL NOT offer found devices that
match a configured device (`DeviceConfig::matches`, by default the same id), and SHALL fail the
setup as already configured if the user entered the address of one, or if the driver pairs a
matching device or changes one into the id of another configured device. A failure for one
configured device SHALL name it. Nothing SHALL be stored then.

#### Scenario: A configured device is found again
- **WHEN** the driver finds a configured device and a new one
- **THEN** only the new one is offered

#### Scenario: Paired as a configured device
- **WHEN** the driver pairs the chosen device and returns it with the id of a configured device
- **THEN** the setup fails as already configured and the list is unchanged

#### Scenario: Found under another id
- **WHEN** a search finds only a device with an id that a configured device matches
- **THEN** the setup fails as already configured, with a message that names the configured device
