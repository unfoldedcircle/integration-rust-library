## MODIFIED Requirements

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
