## MODIFIED Requirements

### Requirement: A first setup adds a device
When a setup is started that is not a reconfiguration, the standard flow SHALL let the user
enter an address or leave it empty, ask the driver for the devices that can be set up, let
the user choose one if there are several or if none was entered, have the driver pair the
chosen device, show the driver's settings pages for it, and store it in place of all stored
devices in one write.

#### Scenario: One of two found devices
- **WHEN** the user leaves the address empty, the driver finds two devices and the user chooses the second
- **THEN** the driver pairs the second device and it is stored

#### Scenario: An address
- **WHEN** the user enters an address and the driver finds one device there
- **THEN** that device is paired without a choice

#### Scenario: Nothing found
- **WHEN** the driver finds no device
- **THEN** the search page is shown again with the error `INVALID_INPUT` and the stored devices stay

#### Scenario: Devices of an earlier installation
- **WHEN** a device is stored and a first setup pairs another one
- **THEN** the stored device is removed and the new one added, only after the pairing

### Requirement: A reconfiguration offers a menu
When a setup is started as a reconfiguration, the standard flow SHALL show the configured
devices in a field `choice` and the actions in a field `action`: `add`, `remove`, `reset`,
`backup_restore`, and `configure` if the driver has settings pages. With an empty list only
`add` and `backup_restore`. `remove` SHALL remove the chosen device, `reset` SHALL continue as
a first setup, `configure` SHALL show the driver's settings pages for the chosen device and
store the result in its place.

#### Scenario: Remove
- **WHEN** the user chooses a device and the action `remove`
- **THEN** the device is removed from the list and the setup is complete

#### Scenario: A driver without settings
- **WHEN** the driver has no settings pages
- **THEN** the menu does not offer `configure`

#### Scenario: A changed device with another id
- **WHEN** the driver's settings pages return the chosen device with a new id
- **THEN** it takes the place of the chosen device in one write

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

#### Scenario: Abort on a settings page
- **WHEN** the driver paired a device and the user aborts on its second settings page
- **THEN** nothing is stored, also not the values of the first settings page

## ADDED Requirements

### Requirement: The search page is shown again when nothing can be set up
When the driver finds no device, or rejects the address the user entered as invalid input, the
standard flow SHALL show the search page again with the error `INVALID_INPUT`, the message and
the values the user entered. A driver whose setup has no search page SHALL fail the setup as
not found instead.

#### Scenario: A wrong address
- **WHEN** the user enters an address and the driver rejects it with the message "Not an IP address"
- **THEN** the search page is shown again with that message, and nothing was stored

#### Scenario: No search page
- **WHEN** a driver without a search page finds no device
- **THEN** the setup fails with the error not found

### Requirement: A setup can search without a search page
A driver SHALL be able to set up its devices without the search page: the standard flow then
asks the driver for the devices in the network and continues with the choice.

#### Scenario: Devices that are always found
- **WHEN** a driver without a search page starts a first setup and finds two devices
- **THEN** the first page the user sees is the choice of the two devices

### Requirement: The driver's settings pages follow the pairing
A driver SHALL be able to declare settings pages by name, in order. After a device is paired,
and for `configure`, the standard flow SHALL ask the driver for the form of each page for the
device as the earlier pages left it, SHALL skip a page without a form, and SHALL give the
values of a page to the driver, which returns the changed device.

#### Scenario: Two settings pages
- **WHEN** a driver declares the pages `connection` and `zones` and a device is paired
- **THEN** the user sees `connection`, then `zones`, and the device is stored with the values of both

#### Scenario: A page without a form
- **WHEN** the driver gives no form for `zones` because the device has no zones
- **THEN** the device is stored after `connection`, and `zones` is not shown

### Requirement: Invalid settings are asked again
When the driver rejects the values of a settings page as invalid input, the standard flow
SHALL show the same page again with the error `INVALID_INPUT` and the driver's message, and
SHALL NOT go on or store anything until the values are accepted or the setup is aborted.

#### Scenario: A port out of range
- **WHEN** the user enters the port 70000 and the driver rejects it with the message "Not a port"
- **THEN** the same settings page is shown again with that message, and nothing was stored

### Requirement: A driver can add fields to the search and choice pages
A driver SHALL be able to add fields to the search page and to the page where the user chooses
a device. The values of the search page SHALL be given to the driver when it searches, and the
values of both pages when it pairs.

#### Scenario: A choice with an option
- **WHEN** a driver adds a checkbox `volume` to the choice page and the user ticks it
- **THEN** the driver sees `volume` as ticked while it pairs the chosen device

### Requirement: The menu offers the driver's own actions
A driver SHALL be able to add its own actions to the field `action` of the menu, each for the
chosen device or for none. The standard flow SHALL run the chosen action, SHALL store the
device the action returns in place of the chosen one, and SHALL store nothing when it returns
none.

#### Scenario: Pair again
- **WHEN** a driver offers the action `repair` for a device and the user chooses a device and `repair`
- **THEN** the driver pairs the chosen device again, and the device it returns is stored in its place

#### Scenario: An action without a change
- **WHEN** the user chooses an action that returns no device
- **THEN** the setup is complete and the list is unchanged

### Requirement: A driver can have a single device
A driver SHALL be able to declare that it has one device, such as a hub, a server or an
account. Its menu SHALL have no field `choice` and SHALL NOT offer `add` or `remove`; its
actions SHALL apply to the one stored device.

#### Scenario: The menu of a hub
- **WHEN** a driver with a single device is set up again
- **THEN** the menu has no field `choice` and offers `reset`, `backup_restore`, `configure` if it has settings pages, and its own actions

### Requirement: Several devices can be set up at once
A driver SHALL be able to let the user choose several of the found devices. The standard flow
SHALL then pair each chosen device and show its settings pages, one device after the other,
and SHALL store all of them in one write, or none if one of them fails.

#### Scenario: Two speakers
- **WHEN** the user chooses two of three found speakers and both are paired
- **THEN** both are stored in one write

#### Scenario: The second pairing fails
- **WHEN** the user chooses two devices and the pairing of the second fails
- **THEN** the setup fails and neither device is stored

### Requirement: The steps of the standard flow are logged
The standard flow SHALL log every step it enters, at debug level, with the name of the step and
the setup it belongs to.

#### Scenario: A first setup
- **WHEN** a first setup searches, pairs a device and stores it
- **THEN** the log names the steps search, discover, choice, pair and store in this order
