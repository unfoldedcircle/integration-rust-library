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
A reconfiguration SHALL show the actions in a field `action`: `add`, `remove`, `reset`,
`backup_restore`, and `configure` if a configured device has settings pages; with an empty
list only `add` and `backup_restore`. `configure` SHALL be selected when offered, `add`
otherwise. `remove` SHALL remove the chosen device, `reset` SHALL continue as a first setup,
`configure` SHALL show the settings pages for the chosen device and store the result in its
place.

#### Scenario: Remove
- **WHEN** the user chooses the action `remove` and then a device
- **THEN** the device is removed from the list and the setup is complete

#### Scenario: A driver without settings
- **WHEN** the driver has no settings pages
- **THEN** the menu does not offer `configure` and has `add` selected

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

### Requirement: The menu can offer the log level
A driver SHALL be able to have the menu of a reconfiguration offer the log level as its last
action, `log_level`. It SHALL show a page with a field `log_level` to override the default log
level or set it back, apply the choice and complete the setup, without a device page.

#### Scenario: Debug for a while
- **WHEN** the user chooses `log_level` and then the level debug
- **THEN** the driver logs at debug, the devices are unchanged, and the setup is complete

#### Scenario: A driver without the log level
- **WHEN** the driver does not offer it
- **THEN** the menu has no action `log_level`

### Requirement: An action for a device asks for the device on its own page
After the user chose an action for a device in the menu, `configure`, `remove` or an own action
for a device, the standard flow SHALL show a page with the configured devices in a field
`device`, for `configure` only those with settings pages, and apply the action to the chosen
one. With one device to choose from, the page SHALL be skipped. Other actions SHALL show no
device page.

#### Scenario: Two devices to configure
- **WHEN** two configured devices have settings pages and the user chooses `configure`
- **THEN** a page asks for one of the two, and the settings pages of the chosen one follow

#### Scenario: One device
- **WHEN** one device is configured and the user chooses `remove`
- **THEN** that device is removed without a device page

#### Scenario: An action for all devices
- **WHEN** the user chooses `backup_restore`, `add`, `reset` or an own action without a device
- **THEN** no device page is shown

### Requirement: A driver can offer enhanced options
A driver SHALL be able to add a checkbox `expert` for enhanced options to the first page of a
first setup and to the menu. The chosen action SHALL run as without it, and the driver SHALL
learn the choice when it builds a settings page, pairs, runs an own action or searches. If
only the enhanced options give a configured device a settings page, `configure` without them
SHALL show the menu again with a message.

#### Scenario: A page only with the enhanced options
- **WHEN** the driver builds a settings page only with the enhanced options and the user ticks `expert` in the menu and chooses `configure`
- **THEN** that page follows the other settings pages, and without the tick it is skipped

#### Scenario: A first setup
- **WHEN** the user ticks `expert` on the search page
- **THEN** the driver learns it in the search, the pairing and the settings pages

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
A driver SHALL be able to add its own actions to the field `action` of the menu, each for a
device or for none. The standard flow SHALL run the chosen action, SHALL store the
device the action returns in place of the chosen one, and SHALL store nothing when it returns
none.

#### Scenario: Pair again
- **WHEN** a driver offers the action `repair` for a device and the user chooses `repair` and a device
- **THEN** the driver pairs the chosen device again, and the device it returns is stored in its place

#### Scenario: An action without a change
- **WHEN** the user chooses an action that returns no device
- **THEN** the setup is complete and the list is unchanged

### Requirement: A driver can have a single device
A driver SHALL be able to declare that it has one device, such as a hub, a server or an
account. Its menu SHALL NOT offer `add` or `remove`, and it SHALL show no device page: its
actions SHALL apply to the one stored device. The standard flow SHALL store at most one device:
a device an action returns SHALL replace it, and a backup with more than one device SHALL be
refused on the same page.

#### Scenario: The menu of a hub
- **WHEN** a driver with a single device is set up again
- **THEN** the menu offers `reset`, `backup_restore`, `configure` if it has settings pages, and its own actions, and no device page follows

#### Scenario: A backup of two hubs
- **WHEN** the user restores a backup with two devices for a driver with a single device
- **THEN** the backup page is shown again with an error, and the stored device stays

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

## REMOVED Requirements

### Requirement: The menu can offer expert settings
**Reason**: A ticked checkbox `expert` replaced the chosen action with the log level page,
unlike existing drivers, where enhanced options add settings and the action still runs.
**Migration**: The log level is the menu action `log_level` ("The menu can offer the log
level"); `with_expert_options` adds the checkbox for the driver's own enhanced options ("A
driver can offer enhanced options").
