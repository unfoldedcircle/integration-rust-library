# websocket-server Specification

## Purpose

Accepts WebSocket connections from Remotes and keeps each one healthy and bounded, so that one
Remote, however it behaves, cannot disturb the driver or the other Remotes.

## Requirements

### Requirement: Remotes connect over WebSocket
The driver SHALL listen on the configured address and accept a WebSocket connection on any
request path. It SHALL serve several Remotes at the same time. Without a configured address it
SHALL listen on all IPv4 interfaces, on the port of the driver metadata or else on port 9090.

#### Scenario: Two Remotes connect
- **WHEN** two Remotes connect to the driver
- **THEN** both connections are established and each is served independently

#### Scenario: The address is in use
- **WHEN** the driver is started on an address another process is bound to
- **THEN** starting fails with an error that names the address

### Requirement: Idle connections are detected
The driver SHALL send a WebSocket ping at the configured interval and SHALL close a connection
from which it has received nothing for the configured timeout, when the timeout is over and
not at a later ping. The defaults are a ping every 20 seconds and a timeout of 40 seconds.

#### Scenario: A Remote stops responding
- **WHEN** a connected Remote sends nothing, not even a pong, for the timeout
- **THEN** the driver closes that connection

#### Scenario: A quiet Remote answers pings
- **WHEN** a Remote sends no messages but answers the pings
- **THEN** the connection stays open

#### Scenario: The timeout ends between two pings
- **WHEN** the ping interval is 300 ms, the timeout 400 ms, and the Remote sends nothing
- **THEN** the connection is closed after about 400 ms, not at the ping at 600 ms

### Requirement: Incoming messages are bounded in size
The driver SHALL reject a WebSocket message larger than the configured maximum by closing that
connection. The default maximum is 256 KiB.

#### Scenario: An oversized message
- **WHEN** a Remote sends a message larger than the maximum
- **THEN** the driver closes that connection and keeps serving the others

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

### Requirement: Shutdown closes connections gracefully
When the driver is shut down, it SHALL stop accepting connections, close every open connection
with WebSocket close code 1001 and finish once they are closed or a grace period of 5 seconds has
passed.

#### Scenario: Shutdown with a connected Remote
- **WHEN** the driver is shut down while a Remote is connected
- **THEN** the Remote receives a close frame with code 1001 and the driver's run call returns without an error

### Requirement: A driver can serve secure WebSocket
When the library is built with the `tls` feature and the driver configures a secure listener
with a certificate and its private key, the driver SHALL accept secure WebSocket connections
on that listener and serve them exactly as plain connections. The plain listener SHALL keep
serving next to it, unless the driver chose to serve secure WebSocket only; then the driver
SHALL NOT listen for plain connections.

#### Scenario: Both listeners
- **WHEN** a driver listens for plain WebSocket on one port and for secure WebSocket on another
- **THEN** a Remote that connects to either port is authenticated and gets its requests answered

#### Scenario: Secure only
- **WHEN** a driver is configured to serve secure WebSocket only
- **THEN** it listens on the secure port alone

### Requirement: A failed TLS handshake affects only its connection
A connection to the secure listener that does not complete the TLS handshake within 10 seconds,
or fails it, SHALL be dropped. The driver SHALL keep serving the other connections and accept
new ones.

#### Scenario: A plain connection to the secure port
- **WHEN** a client sends a plain WebSocket request to the secure listener
- **THEN** the connection is dropped and a Remote that connects with TLS afterwards is served

### Requirement: An unusable TLS configuration is reported before the driver listens
A certificate or key that cannot be read or does not fit together, and the absence of a
cryptography provider, SHALL be reported as an error when the TLS configuration is created,
and SHALL NOT panic.

#### Scenario: Not a certificate
- **WHEN** a driver creates a TLS configuration from a file that holds no certificate
- **THEN** it gets an error that names the problem

### Requirement: Unusable settings are rejected before the driver listens
Binding the driver SHALL fail with an error that names the setting when a setting would fail in
every connection: a heartbeat interval of zero or over a day, a heartbeat timeout shorter than
the interval or over a day, a largest message size of zero, a largest number of connections of
zero, or a command timeout of zero.

#### Scenario: A heartbeat interval of zero
- **WHEN** a driver sets a heartbeat interval of zero and binds
- **THEN** binding fails with an error that names the heartbeat interval

### Requirement: A connection that ends unexpectedly is forgotten
When the task of a connection ends for any reason, including a panic, the driver SHALL forget
the session of that connection.

#### Scenario: The connection task panics
- **WHEN** the task that serves a connection panics
- **THEN** the driver forgets the session, as when the Remote disconnects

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

### Requirement: A stop signal during the start is kept
A driver SHALL be able to catch the stop signals, Ctrl-C and on Unix SIGTERM, before it starts
to serve, and a signal caught then SHALL shut the driver down as soon as it serves, as one that
comes later does.

#### Scenario: SIGTERM while the driver loads its configuration
- **WHEN** the driver catches the signals first in `main` and gets SIGTERM before it serves
- **THEN** the driver shuts down cleanly once it serves, and the process is not ended by the signal
