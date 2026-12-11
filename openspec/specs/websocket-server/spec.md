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
from which it has received nothing for the configured timeout. The defaults are a ping every 20
seconds and a timeout of 40 seconds.

#### Scenario: A Remote stops responding
- **WHEN** a connected Remote sends nothing, not even a pong, for the timeout
- **THEN** the driver closes that connection

#### Scenario: A quiet Remote answers pings
- **WHEN** a Remote sends no messages but answers the pings
- **THEN** the connection stays open

### Requirement: Incoming messages are bounded in size
The driver SHALL reject a WebSocket message larger than the configured maximum by closing that
connection. The default maximum is 256 KiB.

#### Scenario: An oversized message
- **WHEN** a Remote sends a message larger than the maximum
- **THEN** the driver closes that connection and keeps serving the others

### Requirement: A Remote that does not read is disconnected
The driver SHALL bound the messages waiting to be sent to a Remote. When a Remote does not
read them and the bound is reached, or one message cannot be written within the write timeout,
the driver SHALL close that connection instead of waiting for it.

#### Scenario: A stalled Remote
- **WHEN** the messages for one Remote can no longer be queued
- **THEN** that connection is closed and the other Remotes keep receiving their messages

### Requirement: Shutdown closes connections gracefully
When the driver is shut down, it SHALL stop accepting connections, close every open connection
with WebSocket close code 1001 and finish once they are closed or a grace period of 5 seconds has
passed.

#### Scenario: Shutdown with a connected Remote
- **WHEN** the driver is shut down while a Remote is connected
- **THEN** the Remote receives a close frame with code 1001 and the driver's run call returns without an error
