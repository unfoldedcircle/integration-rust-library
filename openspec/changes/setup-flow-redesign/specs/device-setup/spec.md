## RENAMED Requirements

- FROM: `### Requirement: A driver can offer enhanced options`
- TO: `### Requirement: The intro page offers an advanced setup`
- FROM: `### Requirement: The search page is shown again when nothing can be set up`
- TO: `### Requirement: A search that finds nothing can be repeated`
- FROM: `### Requirement: A driver can add fields to the search and choice pages`
- TO: `### Requirement: A driver can ask for what the search needs`

## ADDED Requirements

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

## MODIFIED Requirements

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

### Requirement: The steps of the standard flow are logged
The standard flow SHALL log every step it enters, at debug level, with the name of the step and
the setup it belongs to.

#### Scenario: A first setup
- **WHEN** a first setup with a pre-search page searches, pairs a device and stores it
- **THEN** the log names the steps search, discover, choice, pair and store in this order

## REMOVED Requirements

### Requirement: A setup can search without a search page
**Reason**: The normal path has no search page; a driver asks for what its search needs with a pre-search page, or for nothing.
**Migration**: Drop `without_search_page`. A driver that can't look up an address uses `without_address_entry`.

### Requirement: A first setup can restore a backup
**Reason**: Restoring is an edge case; it moves from the intro page to the advanced setup.
**Migration**: Drop `restore_field` from the intro page; add the `uc.expert` checkbox (`advanced_field`).
