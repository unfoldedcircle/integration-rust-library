## MODIFIED Requirements

### Requirement: A Remote that does not read is disconnected
The driver SHALL bound what waits to be sent to a Remote. The messages the driver sends to one
Remote for one event, such as a request, the end of standby or a change of a device connection,
SHALL count once toward the bound, however many there are. When a Remote does not read and the
bound is reached, or one message cannot be written within the write timeout, the driver SHALL
close that connection instead of waiting for it.

#### Scenario: A stalled Remote
- **WHEN** the messages for one Remote can no longer be queued
- **THEN** that connection is closed and the other Remotes keep receiving their messages

#### Scenario: Many changes at once
- **WHEN** a Remote that reads its messages ends standby after 300 of its subscribed entities changed
- **THEN** it receives an `entity_change` event for each of them and stays connected
