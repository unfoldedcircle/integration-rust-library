# Spec Delta

## ADDED Requirements

### Requirement: The listener also answers requests for artwork
When the library is built with the artwork feature, every listener of the driver SHALL answer an HTTP
GET or HEAD request that does not ask for a WebSocket, on the same port. A WebSocket request SHALL be
accepted on any path as before. Without the feature, nothing but WebSocket is served.

#### Scenario: Both on one port
- **WHEN** a Remote is connected and downloads an artwork from the same address
- **THEN** it receives the image and its WebSocket connection stays open

#### Scenario: A WebSocket request on an artwork path
- **WHEN** a Remote opens a WebSocket on a path that starts with `/artwork/`
- **THEN** the WebSocket connection is established

### Requirement: Downloads take no connections from Remotes
Requests for artwork SHALL have a limit of their own, 8 at a time, and SHALL NOT count toward the number
of open connections once they are recognised. A request over the limit SHALL be answered with 503. One
SHALL be ended after 30 seconds.

#### Scenario: Many downloads
- **WHEN** 8 clients download slowly and a Remote connects
- **THEN** the Remote is served, and a ninth download receives 503

#### Scenario: A client that sends nothing
- **WHEN** a client connects and sends no complete request
- **THEN** its connection is dropped after the 10 seconds a handshake may take
