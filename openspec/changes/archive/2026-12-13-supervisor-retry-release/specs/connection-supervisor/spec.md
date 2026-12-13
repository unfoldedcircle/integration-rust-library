## MODIFIED Requirements

### Requirement: The device is connected while it is wanted
A supervisor SHALL call the connect function of the driver when the device becomes wanted.
When the device is not wanted anymore, it SHALL tell a function whose connection is up to close
it, and SHALL end the function if it has not returned within the grace time. A function whose
connection is not up yet SHALL be ended at once. It SHALL do the same and stop when the device
is removed or the driver stops.

#### Scenario: A Remote subscribes
- **WHEN** a Remote subscribes to an entity of a supervised device
- **THEN** the connect function is called

#### Scenario: The Remote goes to standby
- **WHEN** the only Remote that uses the connected device sends `enter_standby`
- **THEN** the connect function is told to close the connection, and after it returned the device is disconnected and its entities keep their state

#### Scenario: A function that does not return
- **WHEN** the function is told to close the connection and does not return within the grace time
- **THEN** it is ended

#### Scenario: A connect that hangs
- **WHEN** the connect function has not reported the connection up and the only Remote goes to standby
- **THEN** it is ended at once, and a wake right after starts a new attempt

## ADDED Requirements

### Requirement: A retry while an attempt runs is not lost
When the driver asks for a retry while an attempt runs, the supervisor SHALL make the attempt
after it at once, if one is needed.

#### Scenario: New credentials
- **WHEN** the driver asks for a retry while an attempt with old credentials runs, and the attempt fails with refused credentials
- **THEN** the next attempt is made at once
