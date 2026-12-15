## ADDED Requirements

### Requirement: A first setup can restore a backup
The first page of the library for a driver with the standard flow SHALL have the dropdown
`setup_mode` with `new`, selected, and `restore`. When a first setup starts with `restore`, the
flow SHALL show the backup page empty instead of the search, SHALL check the pasted text as a
restore in the menu does, and SHALL store the list as the devices, without a search or a
pairing.

#### Scenario: Restore at the first setup
- **WHEN** a first setup starts with `setup_mode` `restore` and the user pastes a backup of two devices
- **THEN** the two devices are stored, and the driver's `discover` and `pair` are not called

#### Scenario: Not a backup
- **WHEN** the pasted text is not a list of devices
- **THEN** the restore page is shown again with the message, and nothing is stored

#### Scenario: A new device
- **WHEN** a first setup starts with `setup_mode` `new`
- **THEN** the search page is shown
