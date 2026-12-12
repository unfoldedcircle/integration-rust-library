## MODIFIED Requirements

### Requirement: Invalid voice commands are rejected
The driver SHALL answer `voice_start` without a session id with code 400, any other command
for a voice assistant entity with code 501, and `voice_start` of another Remote while a session
of that entity is running with code 503. In none of these cases SHALL the handler be called.

#### Scenario: A second command while one is running
- **WHEN** a Remote sends `voice_start` for an entity whose session another Remote started and is still running
- **THEN** it receives `result` with code 503 and the running session is not disturbed

## ADDED Requirements

### Requirement: A new session of the same Remote replaces the running one
When the Remote that started a running session sends `voice_start` for the same entity again,
the driver SHALL end the running session as if its Remote had disconnected, log a warning, and
start the new session.

#### Scenario: Two voice commands in a row
- **WHEN** a Remote sends `voice_start` with session 9 while its session 8 of the same entity runs
- **THEN** the handler of session 8 is aborted without events to the Remote, and session 9 starts

### Requirement: A handler can wait for the abort of its session
A voice handler SHALL be able to wait until its session is aborted, to end other work at once.

#### Scenario: Waiting for an assistant
- **WHEN** a handler waits for its assistant and the Remote disconnects
- **THEN** the handler learns that the session was aborted
