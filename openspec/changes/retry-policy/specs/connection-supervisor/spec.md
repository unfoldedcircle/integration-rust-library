## ADDED Requirements

### Requirement: The retry policy can be read
A driver SHALL be able to read the supervisor's retry policy without a supervisor: its delays,
the least gap between attempts, the uptime of a stable connection and the jitter, the delay after
a number of failed attempts for a given random sample, and whether an uptime is stable. A driver
SHALL NOT be able to change the policy of the library through it.

#### Scenario: A state machine of the driver
- **WHEN** a driver without a supervisor asks for the delay after three failed attempts with the sample 0
- **THEN** it gets 2 seconds, the delay the supervisor waits with the default policy
