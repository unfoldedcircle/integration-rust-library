## MODIFIED Requirements

### Requirement: Commands have a deadline
The driver SHALL answer a command that is not done within the command timeout, counted from
its arrival and including the time it waited behind other commands, with code 408 and stop
that handler call. A command whose time ran out while it waited SHALL be answered with code 408
without calling its handler. The default timeout is 10 seconds and SHALL be configurable.

#### Scenario: A handler that hangs
- **WHEN** a handler does not finish within the command timeout
- **THEN** the Remote receives `result` with code 408 and the next command of the entity is handled

#### Scenario: A command that waited too long
- **WHEN** a command of a device waits behind a handler of the same device until its command timeout is over
- **THEN** the Remote receives `result` with code 408 and the handler is not called for it

#### Scenario: A command that waited a while
- **WHEN** a command waited 9 of its 10 seconds behind another command
- **THEN** its handler has 1 second left
