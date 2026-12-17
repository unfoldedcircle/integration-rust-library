## ADDED Requirements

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
