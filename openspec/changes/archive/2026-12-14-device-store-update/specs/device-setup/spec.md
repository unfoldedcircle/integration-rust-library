## MODIFIED Requirements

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

## ADDED Requirements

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
