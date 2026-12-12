## MODIFIED Requirements

### Requirement: Handler failures become error responses
When a handler returns an error, the driver SHALL answer with the status code of the error and
its message: 400 bad request, 404 not found, 408 timeout, 409 conflict, 501 not implemented,
503 service unavailable, and 500 for any other failure. A handler that panics SHALL be answered
with code 500 and SHALL NOT affect the connection, other entities or later commands of the same
entity.

#### Scenario: The device is unreachable
- **WHEN** a handler returns the service-unavailable error
- **THEN** the Remote receives `result` with code 503 and the error message

#### Scenario: A handler panics
- **WHEN** a handler panics and the Remote then sends another command for the same entity
- **THEN** the first command is answered with code 500 and the second reaches the handler

#### Scenario: Another IR code while one is sent
- **WHEN** the handler of an IR emitter returns the conflict error
- **THEN** the Remote receives `result` with code 409
