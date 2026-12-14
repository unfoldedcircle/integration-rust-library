## ADDED Requirements

### Requirement: The number of open connections is limited
The driver SHALL keep at most a configurable number of connections open at once, 10 by default,
connections in their handshake included, and SHALL close a connection over the limit at once.
It SHALL log a warning when it starts to refuse connections, not one for each refused
connection. A limit of zero SHALL be rejected when the driver binds.

#### Scenario: Too many connections
- **WHEN** the limit is 2, one Remote is connected and another client holds a connection in its handshake
- **THEN** a third connection is closed at once and the connected Remote is still served

#### Scenario: A place is free again
- **WHEN** one of the connections at the limit closes
- **THEN** the next connection is accepted

## MODIFIED Requirements

### Requirement: Unusable settings are rejected before the driver listens
Binding the driver SHALL fail with an error that names the setting when a setting would fail in
every connection: a heartbeat interval of zero or over a day, a heartbeat timeout shorter than
the interval or over a day, a largest message size of zero, a largest number of connections of
zero, or a command timeout of zero.

#### Scenario: A heartbeat interval of zero
- **WHEN** a driver sets a heartbeat interval of zero and binds
- **THEN** binding fails with an error that names the heartbeat interval
