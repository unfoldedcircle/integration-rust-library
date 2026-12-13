## MODIFIED Requirements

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

## ADDED Requirements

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
