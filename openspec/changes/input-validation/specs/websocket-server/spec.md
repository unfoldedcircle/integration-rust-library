## ADDED Requirements

### Requirement: Unusable settings are rejected before the driver listens
Binding the driver SHALL fail with an error that names the setting when a setting would fail in
every connection: a heartbeat interval of zero or over a day, a heartbeat timeout shorter than
the interval or over a day, a largest message size of zero, or a command timeout of zero.

#### Scenario: A heartbeat interval of zero
- **WHEN** a driver sets a heartbeat interval of zero and binds
- **THEN** binding fails with an error that names the heartbeat interval

### Requirement: A connection that ends unexpectedly is forgotten
When the task of a connection ends for any reason, including a panic, the driver SHALL forget
the session of that connection.

#### Scenario: The connection task panics
- **WHEN** the task that serves a connection panics
- **THEN** the driver forgets the session, as when the Remote disconnects
