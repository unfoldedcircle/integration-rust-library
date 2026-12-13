## MODIFIED Requirements

### Requirement: Configured devices are stored
A driver SHALL be able to keep a list of configured devices, each with an id that is unique
in the list, in a file of its configuration directory. Adding a device whose id is in the
list SHALL replace that device. A change SHALL be in the file before it is visible to the
driver, a change that cannot be stored SHALL fail and change nothing, and a change whose
write has started SHALL complete even if its caller stops waiting.

#### Scenario: A device is added
- **WHEN** a device is added to an empty list and the driver is started again
- **THEN** the list has that device

#### Scenario: The same id again
- **WHEN** a device with the id of a stored device is added
- **THEN** the list has one device with that id, with the new values

#### Scenario: The caller stops waiting
- **WHEN** a device is added and the caller stops waiting after the write has started
- **THEN** the file and the list both have the device

### Requirement: A first setup adds a device
When a setup is started that is not a reconfiguration, the standard flow SHALL let the user
enter an address or leave it empty, ask the driver for the devices that can be set up, let
the user choose one if there are several or if none was entered, have the driver pair the
chosen device, and store it in place of all stored devices in one write. If the driver finds
no device, the setup SHALL fail as not found and the stored devices SHALL stay.

#### Scenario: One of two found devices
- **WHEN** the user leaves the address empty, the driver finds two devices and the user chooses the second
- **THEN** the driver pairs the second device and it is stored

#### Scenario: An address
- **WHEN** the user enters an address and the driver finds one device there
- **THEN** that device is paired without a choice

#### Scenario: Nothing found
- **WHEN** the driver finds no device
- **THEN** the setup fails with the error not found and the stored devices stay

#### Scenario: Devices of an earlier installation
- **WHEN** a device is stored and a first setup pairs another one
- **THEN** the stored device is removed and the new one added, only after the pairing

### Requirement: A reconfiguration offers a menu
When a setup is started as a reconfiguration, the standard flow SHALL show the configured
devices in a field `choice` and the actions in a field `action`: `add`, `remove`, `reset`,
`backup_restore`, and `configure` if the driver can change a device. With an empty list only
`add` and `backup_restore`. `remove` SHALL remove the chosen device, `reset` SHALL continue as
a first setup, `configure` SHALL have the driver change the chosen device and store the
result in its place.

#### Scenario: Remove
- **WHEN** the user chooses a device and the action `remove`
- **THEN** the device is removed from the list and the setup is complete

#### Scenario: A driver without settings
- **WHEN** the driver cannot change a configured device
- **THEN** the menu does not offer `configure`

#### Scenario: A changed device with another id
- **WHEN** the driver returns the changed device with a new id
- **THEN** it takes the place of the chosen device in one write

### Requirement: A device is not added twice
When a device is added in a reconfiguration, the standard flow SHALL NOT offer found devices
that are configured already, and SHALL fail the setup as already configured if the user
entered the address of one, or if the driver pairs or changes a device into the id of another
configured device. Nothing SHALL be stored then.

#### Scenario: A configured device is found again
- **WHEN** the driver finds a configured device and a new one
- **THEN** only the new one is offered

#### Scenario: Paired as a configured device
- **WHEN** the driver pairs the chosen device and returns it with the id of a configured device
- **THEN** the setup fails as already configured and the list is unchanged

### Requirement: An aborted setup stores nothing
When a setup is aborted, the standard flow SHALL stop a search or a pairing that runs and
SHALL NOT change the list afterwards. A first setup or a reset that is aborted SHALL keep the
stored devices.

#### Scenario: Abort during pairing
- **WHEN** the user aborts while the driver pairs a device
- **THEN** the device is not stored

#### Scenario: Abort of a first setup
- **WHEN** a device is stored and the user aborts a first setup
- **THEN** the stored device stays

#### Scenario: Abort of a reset
- **WHEN** a device is stored and the user aborts the pairing after choosing `reset`
- **THEN** the stored device stays
