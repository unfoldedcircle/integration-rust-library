## ADDED Requirements

### Requirement: A backup with a device without an id is refused
A restore SHALL refuse a backup that has a device with an empty id, show the backup page again
with the text and a message that says so, and change nothing.

#### Scenario: A device without an id
- **WHEN** the user restores a backup in which a device has an empty id
- **THEN** the backup page is shown again with the message that a device has no id, and the devices stay as they were
