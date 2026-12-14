## ADDED Requirements

### Requirement: Error answers of handlers are logged
The driver SHALL log every error answer of a command handler with the entity id, the command id
and the error: a failure without a status code of its own as a warning, any other error answer
at debug level.

#### Scenario: A device that is offline
- **WHEN** a handler answers a command with "service unavailable"
- **THEN** a debug log line names the entity, the command and the error
