# entity-registry Specification

## Purpose

Keeps the entities a driver offers and tells Remotes about them, so that a driver can add, change
and remove entities whenever its devices do.

## Requirements

### Requirement: A driver adds entities at any time
A driver SHALL be able to add an entity before and while Remotes are connected. An entity has
an id that is unique in the driver, an entity type, a name, and optionally features, a device
class, options, an icon, a description, an area and initial attributes. Adding an entity whose id
is in use SHALL fail with an error that names the id and leave the existing entity unchanged,
with or without a device. The existing entity SHALL keep executing its commands with its own
handler.

#### Scenario: Adding an entity
- **WHEN** the driver adds a switch entity with the id `switch.desk`
- **THEN** a Remote that requests the available entities receives it

#### Scenario: Adding an entity with an id that is in use
- **WHEN** the driver adds a second entity with the id `switch.desk`
- **THEN** adding fails with an error that names `switch.desk` and the first entity is unchanged

#### Scenario: Adding an entity to a device a second time
- **WHEN** the driver adds the entity `switch.desk` to a device again and adding fails
- **THEN** a later command for `switch.desk` is executed by the handler of the first entity

### Requirement: Remotes retrieve the available entities
The driver SHALL answer `get_available_entities` with an `available_entities` response that
lists the definition of every entity. If the request has an entity type filter, the response
SHALL repeat the filter and list only entities of that type.

#### Scenario: Without a filter
- **WHEN** a Remote sends `get_available_entities` to a driver with a switch and a button
- **THEN** the response lists both with their id, type, name and features

#### Scenario: With a type filter
- **WHEN** a Remote sends `get_available_entities` with the filter `entity_type: button`
- **THEN** the response lists only the button and contains the filter

### Requirement: A Remote is offered only entity types it supports
Once a Remote has reported its supported entity types, the driver SHALL leave entities of
other types out of what it sends to that Remote: the available entities, the entity states and
the `entity_change` events. A Remote that has not reported them SHALL be offered every entity.

#### Scenario: An entity type the Remote does not know
- **WHEN** a Remote that reported its supported types without `ir_emitter` requests the available entities of a driver with an `ir_emitter` entity
- **THEN** the response does not list that entity

#### Scenario: States of an entity type the Remote does not know
- **WHEN** that Remote subscribes to all entities and requests the entity states
- **THEN** the response does not contain the `ir_emitter` entity, and its changes are not sent

### Requirement: Remotes are told about added and changed entities
When an entity is added or its definition is replaced while Remotes are connected, the driver
SHALL send an `entity_available` event with the complete definition to every authenticated
Remote that lists the `webview` entity type and supports the type of the entity. Replacing a
definition SHALL keep the entity's attributes and subscriptions.

#### Scenario: An entity appears at runtime
- **WHEN** the driver adds an entity while a Remote that lists `webview` is connected
- **THEN** that Remote receives `entity_available` with the entity's definition

#### Scenario: An older Remote
- **WHEN** the driver adds an entity while a Remote that does not list `webview` is connected
- **THEN** that Remote receives no event and gets the entity with its next `get_available_entities`

### Requirement: Remotes are told about removed entities
When the driver removes an entity, the driver SHALL send an `entity_removed` event with its id
and type to the Remotes that would be told about a new entity, and SHALL no longer list it,
report its state or accept commands for it.

#### Scenario: An entity disappears at runtime
- **WHEN** the driver removes an entity while a Remote that lists `webview` is connected
- **THEN** that Remote receives `entity_removed` and a later command for the entity is answered with code 404

### Requirement: Entity changes during standby are delivered afterwards
For a Remote in standby the driver SHALL hold back `entity_available` and `entity_removed`
events and send them when the Remote sends `exit_standby`, one event per entity reflecting what
exists then.

#### Scenario: Added during standby
- **WHEN** an entity is added while a Remote is in standby and the Remote then sends `exit_standby`
- **THEN** it receives `entity_available` for that entity after `exit_standby`

### Requirement: The handle of a removed entity changes nothing
A handle of a removed entity SHALL update, redefine and remove nothing, also when an entity
with the same id was added since. Its redefine SHALL fail with an error that names the id as an
unknown entity.

#### Scenario: An old handle after the entity was added again
- **WHEN** the driver removes the entity `a`, adds `a` again with the state `OFF`, and reports `ON` through the old handle
- **THEN** the Remote receives nothing, and the entity states have `OFF`
