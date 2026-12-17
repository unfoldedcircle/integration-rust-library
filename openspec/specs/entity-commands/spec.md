# entity-commands Specification

## Purpose

Brings a command of a Remote to the driver code that executes it and reports the outcome, so that
a driver deals with typed commands and never with message ids, ordering or error responses.

## Requirements

### Requirement: Commands reach the handler of the entity
The driver SHALL hand an `entity_command` request for an existing entity to the command
handler the entity was added with, as a typed command of the entity's kind, and answer the
request with a `result` response with code 200 when the handler succeeds.

#### Scenario: A switch is turned on
- **WHEN** a Remote sends `entity_command` with `cmd_id` `on` for a switch entity
- **THEN** the handler of that entity receives the command "on" and the Remote receives `result` with code 200

### Requirement: Invalid commands do not reach the handler
The driver SHALL answer a command for an entity that does not exist with code 404, a command
without an entity id or command id with code 400, a command id the entity's kind does not know
with code 501, and a command with invalid parameters with code 400. In none of these cases SHALL
the handler be called.

#### Scenario: An unknown entity
- **WHEN** a Remote sends `entity_command` for an entity id the driver does not have
- **THEN** it receives `result` with code 404

#### Scenario: An unknown command
- **WHEN** a Remote sends `entity_command` with `cmd_id` `fly` for a switch entity
- **THEN** it receives `result` with code 501 and the handler is not called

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

### Requirement: Commands of an entity run in order, entities run independently
The driver SHALL call the handler of an entity for one command at a time, in the order the
commands arrived. Commands of different entities that do not belong to the same device SHALL be
handled concurrently. While a handler runs, the driver SHALL keep answering other requests.

#### Scenario: Two commands for one entity
- **WHEN** a Remote sends two commands for the same entity in quick succession
- **THEN** the handler finishes the first before it receives the second

#### Scenario: A slow entity does not block another
- **WHEN** the handler of one entity is still running and a command for another entity arrives
- **THEN** the second command is handled and answered without waiting for the first

### Requirement: Waiting commands are bounded
The driver SHALL keep at most 32 commands waiting per entity and answer a command that
arrives beyond that with code 503.

#### Scenario: A flood of commands
- **WHEN** commands for one entity arrive faster than its handler finishes until 32 are waiting
- **THEN** the next command is answered with code 503 at once

### Requirement: Waiting commands of a removed entity are not executed
Commands that wait for the handler of an entity when the entity is removed SHALL be answered
with code 404, also when an entity with the same id was added since. They SHALL NOT reach the
handler of the new entity.

#### Scenario: Removed and added again
- **WHEN** commands for an entity of a device wait, the driver removes the entity and adds an entity with the same id
- **THEN** the waiting commands are answered with code 404 and the handler of the new entity does not receive them

### Requirement: A failure of a handler has the error code of the API model
A command whose handler failed for a reason without a status code of its own SHALL be answered
with code 500 and the error code `INTERNAL_ERROR`, the code the UC API model uses for it.

#### Scenario: A handler fails
- **WHEN** a handler returns a failure without a status code of its own
- **THEN** the Remote receives `result` with code 500 and the error code `INTERNAL_ERROR`

### Requirement: Error answers of handlers are logged
The driver SHALL log every error answer of a command handler with the entity id, the command id
and the error: a failure without a status code of its own as a warning, any other error answer
at debug level.

#### Scenario: A device that is offline
- **WHEN** a handler answers a command with "service unavailable"
- **THEN** a debug log line names the entity, the command and the error

### Requirement: A command handler can be tested alone
With the feature `testing`, the library SHALL offer a handle of an entity of no running driver
whose updates a test can read, as attributes by their names in the Integration API. The other
calls of such a handle SHALL fail as with a stopped driver. The status code of a `CommandError`
SHALL be readable.

#### Scenario: A handler reports a state
- **WHEN** a test runs a switch handler with a test handle and the command on
- **THEN** the test reads an update with `state` `ON`

#### Scenario: The status of an error
- **WHEN** a handler returns `CommandError::NotImplemented`
- **THEN** its status is 501

### Requirement: An entity definition can be read
The library SHALL return the definition of an entity as a Remote receives it in
`available_entities`, without its attributes.

#### Scenario: The features of a switch
- **WHEN** a switch is defined with the feature toggle
- **THEN** its definition has the type `switch` and the features `["toggle"]`

### Requirement: A typed command names its command id
Each typed command SHALL return the command id of the Integration API that it is read from; a
simple command SHALL return its name.

#### Scenario: The name of a media player command
- **WHEN** a handler gets the command `play_pause` of a media player
- **THEN** the name of the typed command is `play_pause`
