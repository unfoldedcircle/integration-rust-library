# device-setup Specification

## Purpose

Gives a driver with several devices the stored list of its devices and the setup flow that
manages the list, so that the driver writes only how a device is found and paired.

## Requirements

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

### Requirement: The driver is told how the list changed
A driver SHALL be able to follow the list as a sequence of changes: a device was added, was
changed, or was removed. A changed device SHALL come with its values before and after the
change. The sequence SHALL start with an added device for each device that is stored, and
SHALL lead to the current list however slowly the driver reads it.

#### Scenario: A driver starts with two stored devices
- **WHEN** the driver starts to follow the list
- **THEN** it is told of two added devices

#### Scenario: A device is removed in a setup
- **WHEN** a setup removes a device
- **THEN** the running driver is told that this device was removed

#### Scenario: A device is renamed in a setup
- **WHEN** a setup changes the name of a device
- **THEN** the running driver is told of the change with the device before and after it, and can see that only the name changed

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

### Requirement: The configured devices can be backed up
The action `backup_restore` SHALL show a page with a text field `config` that holds the
configured devices as JSON, in the form the driver stores them. A text that is sent back
unchanged SHALL change nothing and complete the setup.

#### Scenario: A backup
- **WHEN** the user chooses `backup_restore` and confirms the page as it is
- **THEN** the page showed the configured devices as JSON, the list is unchanged and the setup is complete

### Requirement: A backup can be restored
When the text field `config` is sent back with a list of devices of the driver, the standard
flow SHALL replace all configured devices with that list and complete the setup. A text that
is not such a list, or that has an id more than once, SHALL be refused on the same page,
which keeps the text, and SHALL change nothing.

#### Scenario: A restore
- **WHEN** the user replaces the text with a backup of two devices and confirms
- **THEN** the list has exactly these two devices and the running driver is told of the changes

#### Scenario: Not a backup
- **WHEN** the user sends a text that is not a list of devices
- **THEN** the page is shown again with an error and the text, and the list is unchanged

#### Scenario: An id twice
- **WHEN** the text has two devices with the same id
- **THEN** the page is shown again with an error, and the list is unchanged

### Requirement: The menu can offer expert settings
A driver SHALL be able to have the menu of a reconfiguration offer expert settings with a
checkbox `expert`, unticked. When the user ticks it, the standard flow SHALL show the expert
settings instead of doing the chosen action: a field `log_level` to override the default log
level or set it back. The choice SHALL be applied and the setup SHALL complete.

#### Scenario: Debug for a while
- **WHEN** the user ticks `expert`, chooses any action and then the level debug
- **THEN** the driver logs at debug, the action was not done, and the setup is complete

#### Scenario: A driver without expert settings
- **WHEN** the driver does not offer them
- **THEN** the menu has no checkbox `expert`

### Requirement: A stored device can be changed in place
A driver SHALL be able to change one stored device by its id with a change that is made on the
device as it is stored at that moment, so that a change of a setup stored meanwhile is kept. It
SHALL be told whether there was a device with that id.

#### Scenario: The driver learns a new address during a setup
- **WHEN** a setup stores new credentials for a device and the driver changes the address of that device at the same time
- **THEN** the stored device has the new credentials and the new address

### Requirement: A second device with the same id is reported
When a stored list or a list that replaces it has a device with the id of an earlier one, the
driver SHALL keep the earlier one and log a warning that names the id.

#### Scenario: A file edited by hand
- **WHEN** the stored list has two devices with the same id
- **THEN** the list has the first of them and a warning names the id

### Requirement: A backup with a device without an id is refused
A restore SHALL refuse a backup that has a device with an empty id, show the backup page again
with the text and a message that says so, and change nothing.

#### Scenario: A device without an id
- **WHEN** the user restores a backup in which a device has an empty id
- **THEN** the backup page is shown again with the message that a device has no id, and the devices stay as they were
