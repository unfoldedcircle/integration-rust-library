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
When a setup is started that is not a reconfiguration, the standard flow SHALL show the driver's
pre-search page if it has one, ask the driver for the devices in the network, let the user choose
one, have the driver pair it, show the driver's settings pages for it, and store it in place of
all stored devices in one write. The normal path SHALL NOT show an address field or a restore.

#### Scenario: One of two found devices
- **WHEN** the driver finds two devices and the user chooses the second
- **THEN** the driver pairs the second device and it is stored

#### Scenario: An address
- **WHEN** the user did not tick the advanced setup
- **THEN** no page of the setup has the library's address field

#### Scenario: Nothing found
- **WHEN** the driver finds no device
- **THEN** a page says that no device was found and how to make it findable, and the stored devices stay

#### Scenario: Devices of an earlier installation
- **WHEN** a device is stored and a first setup pairs another one
- **THEN** the stored device is removed and the new one added, only after the pairing

### Requirement: A reconfiguration offers a menu
A reconfiguration SHALL show the actions in a field `uc.action`: `configure` if a configured device
has settings pages, `add`, `remove`, `reset`, the driver's actions, and in the advanced setup also
`backup`, `restore`, the log level and the driver's advanced actions. `configure` SHALL be selected when offered, `add`
otherwise. `remove` SHALL remove the chosen device, `add` and `reset` SHALL continue as a first
setup, `configure` SHALL store the settings in the device's place.

#### Scenario: Remove
- **WHEN** the user chooses the action `remove` and then a device
- **THEN** the device is removed from the list and the setup is complete

#### Scenario: A driver without settings
- **WHEN** the driver has no settings pages
- **THEN** the menu does not offer `configure` and has `add` selected

#### Scenario: A changed device with another id
- **WHEN** the driver's settings pages return the chosen device with a new id
- **THEN** it takes the place of the chosen device in one write

#### Scenario: The normal menu
- **WHEN** the user did not tick the advanced setup
- **THEN** the menu offers no `backup`, `restore`, log level or action of the driver marked advanced

### Requirement: A device is not added twice
When a device is added in a reconfiguration, the standard flow SHALL NOT offer found devices that
match a configured device (`DeviceConfig::matches`, by default the same id). When all found
devices match, it SHALL continue as when nothing is found, with a message that names the
configured device if there is one. It SHALL fail the setup as already configured if the driver
pairs a matching device or changes one into the id of another configured device.

#### Scenario: A configured device is found again
- **WHEN** the driver finds a configured device and a new one
- **THEN** only the new one is offered

#### Scenario: Paired as a configured device
- **WHEN** the driver pairs the chosen device and returns it with the id of a configured device
- **THEN** the setup fails as already configured and the list is unchanged

#### Scenario: Found under another id
- **WHEN** a search finds only a device with an id that a configured device matches
- **THEN** the page for nothing found names the configured device, and the list is unchanged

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
The action `backup` of the advanced setup SHALL show a page with a text field `uc.config` that holds
the configured devices as JSON, in the form the driver stores them, and SHALL be offered only
when a device is configured. The text sent back SHALL change nothing, and the setup SHALL
complete.

#### Scenario: A backup
- **WHEN** the user chooses `backup` and confirms the page
- **THEN** the page showed the configured devices as JSON, the list is unchanged and the setup is complete

### Requirement: A backup can be restored
The action `restore` of the advanced setup SHALL show a page with an empty text field `uc.config`. A
list of devices of the driver sent back SHALL replace all configured devices and complete the
setup. A text that is not such a list, or that has an id more than once, SHALL be refused on the
same page, which keeps the text, and SHALL change nothing.

#### Scenario: A restore
- **WHEN** the user pastes a backup of two devices on the restore page and confirms
- **THEN** the list has exactly these two devices and the running driver is told of the changes

#### Scenario: Not a backup
- **WHEN** the user sends a text that is not a list of devices
- **THEN** the page is shown again with an error and the text, and the list is unchanged

#### Scenario: An id twice
- **WHEN** the text has two devices with the same id
- **THEN** the page is shown again with an error, and the list is unchanged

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

### Requirement: The menu can offer the log level
A driver SHALL be able to have the menu of an advanced reconfiguration offer the log level as its
last action, `log_level`. It SHALL show a page with a field `uc.log_level` to override the default
log level or set it back, apply the choice and complete the setup, without a device page.

#### Scenario: Debug for a while
- **WHEN** the user ticks the advanced setup, chooses `log_level` and then the level debug
- **THEN** the driver logs at debug, the devices are unchanged, and the setup is complete

#### Scenario: A driver without the log level
- **WHEN** the driver does not offer it
- **THEN** the menu has no action `log_level`

### Requirement: An action for a device asks for the device on its own page
After the user chose an action for a device in the menu, `configure`, `remove` or an own action
for a device, the standard flow SHALL show a page with the configured devices in a field
`uc.device`, for `configure` only those with settings pages, and apply the action to the chosen
one. With one device to choose from, the page SHALL be skipped, except for `remove`. Other
actions SHALL show no device page.

#### Scenario: Two devices to configure
- **WHEN** two configured devices have settings pages and the user chooses `configure`
- **THEN** a page asks for one of the two, and the settings pages of the chosen one follow

#### Scenario: One device
- **WHEN** one device is configured and the user chooses `remove`
- **THEN** the device page lists that device, and it is removed only after the user confirms the page

#### Scenario: An action for all devices
- **WHEN** the user chooses `backup`, `restore`, `add`, `reset` or an own action without a device
- **THEN** no device page is shown

### Requirement: The intro page offers an advanced setup
A driver SHALL be able to offer the advanced setup with a checkbox `uc.expert` on its intro page.
When the user ticks it, the setup SHALL offer the address, the restore, the backup and the log
level, and the driver SHALL learn the choice when it builds a settings page, pairs, runs an own
action or searches. Without the tick none of these SHALL be offered.

#### Scenario: A page only with the enhanced options
- **WHEN** the driver builds a settings page only for the advanced setup and the user ticks `uc.expert` and chooses `configure`
- **THEN** that page follows the other settings pages, and without the tick it is skipped

#### Scenario: A first setup
- **WHEN** the user ticks `uc.expert` on the intro page and searches the network
- **THEN** the driver learns it in the search, the pairing and the settings pages

### Requirement: A search that finds nothing can be repeated
When the driver finds no device, or rejects the search values as invalid input, the standard flow
SHALL show the driver's pre-search page again with the message, or without one a page that says
how to make the device findable, whose confirmation searches again. On the address path it SHALL
show the address page again with the message and the values the user entered.

#### Scenario: A wrong address
- **WHEN** the user enters an address and the driver rejects it with the message "Not an IP address"
- **THEN** the address page is shown again with that message, and nothing was stored

#### Scenario: No search page
- **WHEN** a driver without a pre-search page finds no device and the user confirms the page that says so
- **THEN** the driver is asked for the devices again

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

### Requirement: A driver can ask for what the search needs
A driver SHALL be able to give a pre-search page with what its search or lookup needs, shown
before the search, and to add fields to the page where the user chooses a device. The values of
the pre-search page SHALL be given to the driver when it searches, and the values of both pages
when it pairs.

#### Scenario: A choice with an option
- **WHEN** a driver adds a checkbox `volume` to the choice page and the user ticks it
- **THEN** the driver sees `volume` as ticked while it pairs the chosen device

#### Scenario: An account for the search
- **WHEN** a driver's pre-search page asks for an e-mail and the user enters one
- **THEN** the driver's search gets the e-mail

### Requirement: The menu offers the driver's own actions
A driver SHALL be able to add its own actions to the field `uc.action` of the menu, each for a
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
a device an action returns SHALL replace it, and a restore with more than one device SHALL be
refused on the same page.

#### Scenario: The menu of a hub
- **WHEN** a driver with a single device is set up again in the advanced setup
- **THEN** the menu offers `reset`, `backup`, `restore`, `configure` if it has settings pages, and its own actions, and no device page follows

#### Scenario: A backup of two hubs
- **WHEN** the user restores a backup with two devices for a driver with a single device
- **THEN** the restore page is shown again with an error, and the stored device stays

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
- **WHEN** a first setup with a pre-search page searches, pairs a device and stores it
- **THEN** the log names the steps search, discover, choice, pair and store in this order

### Requirement: What the driver stores during a setup is kept
When the standard flow stores a device in place of a stored device with the same id, after the
settings pages, an own menu action or a pairing, it SHALL store the result of `DeviceSetup::merge`
of the device as it was when the setup took its copy, the device as it is stored at that moment,
and the device of the setup, in the same change of the store. The default of `merge` SHALL be
the device of the setup. A restored or new device SHALL be stored without `merge`.

#### Scenario: An address learned during the settings pages
- **WHEN** the driver stores a new address of a device while the user is on its settings page, and its `merge` keeps the stored address
- **THEN** the device is stored with the settings of the page and the new address

#### Scenario: A device paired again in a reset
- **WHEN** the driver stores a new address of a configured device while the user pairs it again in a reset, and its `merge` keeps the stored address
- **THEN** the device is stored with the settings of the setup and the new address

#### Scenario: The device before the setup
- **WHEN** the user configures a device whose address the driver changes meanwhile
- **THEN** `merge` gets the device with the address it had when the user chose it

### Requirement: The advanced setup can enter an address or restore a backup
In the advanced setup, a first setup, `add` and `reset` SHALL first show a page with a choice:
`search`, the normal path; `address`, a page with the library's address field and the driver's
pre-search fields, whose device is paired without a choice; and, except for `add`, `restore`.
`address` SHALL NOT be offered when the driver declared it can't look up an address.

#### Scenario: A device that discovery can't find
- **WHEN** the user ticks the advanced setup, chooses `address` and enters the address of a device
- **THEN** the driver looks the device up at that address and pairs it without a choice page

#### Scenario: Restore at the first setup
- **WHEN** the user ticks the advanced setup, chooses `restore` and pastes a backup of two devices
- **THEN** the two devices are stored, and the driver's `discover` and `pair` are not called

### Requirement: The fields of the library have ids of their own
The ids of the fields of the standard flow SHALL start with `uc.`, and a driver SHALL be able to
read them. A field of the driver whose id starts with `uc.` SHALL be left out of the pages that
show its fields with the library's, with an error in the log. The driver SHALL be able to tell
the pre-search page from the address page.

#### Scenario: A note of the driver on the address page
- **WHEN** the driver's pre-search page has a note with the id `info` and the user enters an address in the advanced setup
- **THEN** the address page shows the note below the library's address

#### Scenario: A field with an id of the library
- **WHEN** the driver's pre-search page has a field with the id `uc.address`
- **THEN** the page is shown without it, and the log has an error that names it

### Requirement: The driver can refuse a backup
Before a restored backup replaces the configured devices, after the library's checks, the
standard flow SHALL let the driver check its devices. A backup the driver refuses as invalid
input SHALL show the restore page again with the driver's message and the pasted text, and SHALL
change nothing.

#### Scenario: A key that does not load
- **WHEN** the user restores a well-formed backup that the driver refuses as invalid input
- **THEN** the restore page is shown again with the driver's message and the text, and the devices stay as they were

#### Scenario: An accepted backup
- **WHEN** the driver accepts the backup
- **THEN** it replaces the configured devices

### Requirement: A configured device that needs the user is marked
A driver SHALL be able to give a reason why a configured device needs the user. The device page
SHALL list such a device with a mark and the reason, in each language of the reason, and SHALL
preselect the first marked device for an own action for a device.

#### Scenario: A TV that has to be paired again
- **WHEN** the driver gives TV 2 the reason "Pair again" and the user chooses the own action "pair again" for a device
- **THEN** the device page lists `! TV 2 (2): Pair again` and has TV 2 selected

#### Scenario: Removing a device
- **WHEN** a device is marked and the user chooses `remove`
- **THEN** the device page shows the mark and has the first device selected
