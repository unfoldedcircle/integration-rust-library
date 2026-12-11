# Spec Delta

## REMOVED Requirements

### Requirement: The driver's device state follows its devices
**Reason**: The device state of the Integration API is the state of the integration driver. Deriving it from device connections made a driver report `DISCONNECTED` or `ERROR` while it worked, which can end the communication of a Remote with the driver.
**Migration**: A driver that wants to report a state of its own sets it with `IntegrationHandle::set_device_state`. What Remotes see of a device that cannot be used is the state of its entities.

## ADDED Requirements

### Requirement: A device connection does not change the device state of the driver
Setting the connection of a device, and removing a device, SHALL NOT change the device state
of the driver and SHALL NOT send a `device_state` event.

#### Scenario: The only device is unreachable
- **WHEN** the driver sets its only device to unreachable
- **THEN** the entities of the device become unavailable, no `device_state` event is sent, and the device state stays `CONNECTED`

#### Scenario: A state the driver set
- **WHEN** the driver set its device state to `ERROR` and then sets a device to connected
- **THEN** the device state stays `ERROR`
