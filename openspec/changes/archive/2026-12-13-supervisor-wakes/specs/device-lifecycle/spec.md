## MODIFIED Requirements

### Requirement: A device knows when a Remote starts to use it
For each device the driver SHALL provide a signal that fires each time a Remote starts to
use the device: when a Remote that did not use the device becomes authenticated, awake,
connected and subscribed to one of its entities, and when a Remote that uses it sends
`connect`. The signal SHALL fire also while another Remote uses the device already, and SHALL
NOT be lost when the device stops being used and is used again before the driver code looked.

#### Scenario: A Remote wakes up
- **WHEN** the only Remote that uses a device sends `enter_standby` and then `exit_standby`
- **THEN** the signal fires once

#### Scenario: A second Remote
- **WHEN** a Remote uses a device and a second Remote subscribes to one of its entities
- **THEN** the signal fires, and whether the device is wanted does not change

#### Scenario: A further entity
- **WHEN** a Remote that uses a device subscribes to another entity of it
- **THEN** the signal does not fire

#### Scenario: A Remote asks to connect
- **WHEN** a Remote that uses a device sends `connect`
- **THEN** the signal fires, and whether the device is wanted does not change

## ADDED Requirements

### Requirement: Whether a device is wanted and its wakes change together
The driver SHALL change whether a device is wanted and the signal that a Remote started to
use it in one step, so that code that sees the device wanted also sees the wake that came with
it.

#### Scenario: The first Remote
- **WHEN** the first Remote subscribes to an entity of a device
- **THEN** one change makes the device wanted and fires the signal
