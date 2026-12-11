# device-setup Specification

## Purpose

Gives a driver with several devices the stored list of its devices and the setup flow that
manages the list, so that the driver writes only how a device is found and paired.

## Requirements

### Requirement: Configured devices are stored
A driver SHALL be able to keep a list of configured devices, each with an id that is unique
in the list, in a file of its configuration directory. Adding a device whose id is in the
list SHALL replace that device. A change SHALL be in the file before it is visible to the
driver, and a change that cannot be stored SHALL fail and change nothing.

#### Scenario: A device is added
- **WHEN** a device is added to an empty list and the driver is started again
- **THEN** the list has that device

#### Scenario: The same id again
- **WHEN** a device with the id of a stored device is added
- **THEN** the list has one device with that id, with the new values

### Requirement: The driver is told how the list changed
A driver SHALL be able to follow the list as a sequence of changes: a device was added, was
changed, or was removed. The sequence SHALL start with an added device for each device that
is stored, and SHALL lead to the current list however slowly the driver reads it.

#### Scenario: A driver starts with two stored devices
- **WHEN** the driver starts to follow the list
- **THEN** it is told of two added devices

#### Scenario: A device is removed in a setup
- **WHEN** a setup removes a device
- **THEN** the running driver is told that this device was removed

### Requirement: A first setup adds a device
When a setup is started that is not a reconfiguration, the standard flow SHALL empty the
list, let the user enter an address or leave it empty, ask the driver for the devices that
can be set up, let the user choose one if there are several or if none was entered, have the
driver pair the chosen device, and store the result. If the driver finds no device, the
setup SHALL fail as not found.

#### Scenario: One of two found devices
- **WHEN** the user leaves the address empty, the driver finds two devices and the user chooses the second
- **THEN** the driver pairs the second device and it is stored

#### Scenario: An address
- **WHEN** the user enters an address and the driver finds one device there
- **THEN** that device is paired without a choice

#### Scenario: Nothing found
- **WHEN** the driver finds no device
- **THEN** the setup fails with the error not found

### Requirement: A reconfiguration offers a menu
When a setup is started as a reconfiguration, the standard flow SHALL show the configured
devices in a field `choice` and the actions in a field `action`: `add`, `remove` and
`reset`, and `configure` if the driver can change a configured device. With an empty list it
SHALL offer `add` only. `remove` SHALL remove the chosen device, `reset` SHALL empty the
list and continue as a first setup, `configure` SHALL have the driver change the chosen
device and store the result.

#### Scenario: Remove
- **WHEN** the user chooses a device and the action `remove`
- **THEN** the device is removed from the list and the setup is complete

#### Scenario: A driver without settings
- **WHEN** the driver cannot change a configured device
- **THEN** the menu does not offer `configure`

### Requirement: A device is not added twice
When a device is added in a reconfiguration, the standard flow SHALL NOT offer found devices
that are configured already, and SHALL fail the setup as already configured if the user
entered the address of one.

#### Scenario: A configured device is found again
- **WHEN** the driver finds a configured device and a new one
- **THEN** only the new one is offered

### Requirement: An aborted setup stores nothing
When a setup is aborted, the standard flow SHALL stop a search or a pairing that runs and
SHALL NOT change the list afterwards.

#### Scenario: Abort during pairing
- **WHEN** the user aborts while the driver pairs a device
- **THEN** the device is not stored

### Requirement: The pages of the standard flow are translated
Every text of the pages and errors of the standard flow SHALL come from the catalog of
translations of the library, in every language the catalog has. A driver SHALL be able to
replace single texts by their keys.

#### Scenario: A German Remote
- **WHEN** the menu is shown
- **THEN** its title, labels and actions have German entries

#### Scenario: A driver words the address note for its devices
- **WHEN** a driver gives its own text for the key of the address note
- **THEN** the address page shows the driver's text, and the texts of the library elsewhere
