## MODIFIED Requirements

### Requirement: A reconfiguration offers a menu
When a setup is started as a reconfiguration, the standard flow SHALL show the configured
devices in a field `choice` and the actions in a field `action`: `add`, `remove`, `reset`,
`backup_restore`, and `configure` if the driver can change a device. With an empty list only
`add` and `backup_restore`. `remove` SHALL remove the chosen device, `reset` SHALL empty the
list and continue as a first setup, `configure` SHALL have the driver change the chosen
device and store it.

#### Scenario: Remove
- **WHEN** the user chooses a device and the action `remove`
- **THEN** the device is removed from the list and the setup is complete

#### Scenario: A driver without settings
- **WHEN** the driver cannot change a configured device
- **THEN** the menu does not offer `configure`

## ADDED Requirements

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
