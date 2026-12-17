# connection-supervisor Specification

## Purpose

Keeps a device of a driver connected while a Remote uses it, so that a driver only writes how
to connect and what to do while connected.

## Requirements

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

### Requirement: A wake or a request of the driver tries again at once
When a Remote starts to use the device, or the driver asks for it, while the supervisor waits
for the next attempt or for a Remote, it SHALL make the attempt at once, at least 50 ms after
the last attempt ended, and start the delays over.

#### Scenario: A Remote wakes up while the supervisor waits
- **WHEN** the supervisor waits 30 seconds for the next attempt and a Remote wakes up
- **THEN** the attempt is made at once

#### Scenario: A Remote wakes up after the delay
- **WHEN** the supervisor waited the longest delay, the Remote slept through its end, and wakes up
- **THEN** the attempt is made at once, and the attempt after it waits the first delay

### Requirement: Refused credentials end the attempts
When the connect function reports that the device refused the credentials, the supervisor
SHALL set the device to unreachable and SHALL make no further attempt until a Remote starts
to use the device or the driver asks for an attempt.

#### Scenario: A wrong password
- **WHEN** the connect function reports refused credentials
- **THEN** it is not called again while nothing else happens

#### Scenario: The driver has new credentials
- **WHEN** the attempts ended for refused credentials and the driver asks for an attempt
- **THEN** the connect function is called

### Requirement: The connect function learns about wakes
While the connect function runs, it SHALL be able to wait for the moment a Remote starts to
use the device, so that it can read the state of the device again.

#### Scenario: A second Remote wakes up
- **WHEN** the device is connected and a second Remote starts to use it
- **THEN** the connect function is told

### Requirement: Attempts are never made in a tight loop
The supervisor SHALL start an attempt no sooner than 50 ms after the previous attempt ended,
and SHALL take an initial delay below 50 ms as 50 ms.

#### Scenario: No delay asked for
- **WHEN** the driver sets an initial delay of zero and the connect function fails at once, again and again
- **THEN** at least 50 ms pass between the end of each attempt and the start of the next

### Requirement: A delay counts from the start of an attempt
The delay before the next attempt SHALL count from the start of an attempt that did not
connect, and from the end of a connection that was up.

#### Scenario: A slow attempt
- **WHEN** the initial delay is 200 ms and the connect function fails after 300 ms
- **THEN** the next attempt starts 50 ms after it ended

### Requirement: A retry while an attempt runs is not lost
When the driver asks for a retry while an attempt runs, the supervisor SHALL make the attempt
after it at once, if one is needed.

#### Scenario: New credentials
- **WHEN** the driver asks for a retry while an attempt with old credentials runs, and the attempt fails with refused credentials
- **THEN** the next attempt is made at once

### Requirement: The retry policy can be read
A driver SHALL be able to read the supervisor's retry policy without a supervisor: its delays,
the least gap between attempts, the uptime of a stable connection and the jitter, the delay after
a number of failed attempts for a given random sample, and whether an uptime is stable. A driver
SHALL NOT be able to change the policy of the library through it.

#### Scenario: A state machine of the driver
- **WHEN** a driver without a supervisor asks for the delay after three failed attempts with the sample 0
- **THEN** it gets 2 seconds, the delay the supervisor waits with the default policy
