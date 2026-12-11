# Spec Delta

## MODIFIED Requirements

### Requirement: The connection of the device is reported
The supervisor SHALL report every phase of the connection of the device: connecting when it
starts an attempt, connected when the connect function reports that the connection is up,
unreachable when an attempt fails and while it waits before the next attempt, and
disconnected after the function closed a connection that was up because the device is not
wanted anymore.

#### Scenario: A reconnect at a wake
- **WHEN** a Remote wakes up and the supervisor starts an attempt
- **THEN** the entities of the device are unavailable until the connect function reports the connection as up

#### Scenario: The device does not answer
- **WHEN** the connect function fails
- **THEN** the entities of the device are unavailable until an attempt succeeds

#### Scenario: The state of the driver
- **WHEN** the supervisor connects, fails and connects again
- **THEN** no `device_state` event is sent

### Requirement: A lost connection is tried again with a growing delay
While the device is wanted, the supervisor SHALL call the connect function again after it
returned. The first attempt, and the attempt after a connection that was up for the stable
time, SHALL be made at once. Each further attempt SHALL wait: the initial delay, then twice
the delay before, up to the maximum delay, each shortened by a random part of up to a fifth.
A connect function that panics SHALL count as a failed attempt.

#### Scenario: The device is off
- **WHEN** the connect function fails three times
- **THEN** the second attempt came after about the initial delay and the third after about twice that

#### Scenario: The device closes a connection that was up for long
- **WHEN** a connection was up for the stable time and the connect function returns
- **THEN** the next attempt is made at once
