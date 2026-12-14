## MODIFIED Requirements

### Requirement: Repeated malformed messages end the connection
The driver SHALL close a connection with WebSocket close code 1008 after 10 malformed messages
in a row. A well-formed message SHALL reset the count, a text message and a voice frame alike.

#### Scenario: A Remote sends only garbage
- **WHEN** a Remote sends 10 malformed messages one after the other
- **THEN** the driver closes the connection with code 1008

#### Scenario: Garbage around a voice frame
- **WHEN** a Remote sends 9 malformed messages, a voice frame and 9 malformed messages
- **THEN** the connection stays open
