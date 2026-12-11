# Spec Delta

## MODIFIED Requirements

### Requirement: The driver reports its device state
The driver SHALL answer `get_device_state` and the `connect` event with a `device_state` event
that carries the state the driver set last. Before the driver sets a state, it is `CONNECTED`:
a driver that runs can be talked to.

#### Scenario: Requesting the state
- **WHEN** a Remote sends `get_device_state` after the driver set the state to error
- **THEN** it receives a `device_state` event with state `ERROR`

#### Scenario: A driver that set no state
- **WHEN** a Remote sends `get_device_state` to a driver that never set its device state
- **THEN** it receives a `device_state` event with state `CONNECTED`
