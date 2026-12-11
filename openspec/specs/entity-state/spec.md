# entity-state Specification

## Purpose

Keeps the attributes of every entity and brings changes to the Remotes that subscribed, so that a
driver only reports what its device says and never tracks who needs to hear it.

## Requirements

### Requirement: The library keeps the attributes of every entity
The driver SHALL accept an attribute update for any existing entity at any time, whether or
not a Remote is connected or subscribed, and keep the latest value of every attribute. An update
for an entity that does not exist SHALL be ignored.

#### Scenario: An update before any Remote connects
- **WHEN** the driver updates the state of an entity while no Remote is connected and a Remote later subscribes and requests the entity states
- **THEN** the Remote receives the updated state

### Requirement: Remotes subscribe to entities
The driver SHALL keep the subscriptions of each Remote separately and answer `subscribe_events`
and `unsubscribe_events` with a `result` response with code 200. A request without entity ids
SHALL apply to all entities. A subscription for an id that does not exist SHALL be kept and
apply once an entity with that id is added.

#### Scenario: Two Remotes with different subscriptions
- **WHEN** one Remote subscribes to entity A, another to entity B, and A changes
- **THEN** only the first Remote receives `entity_change`

#### Scenario: Subscribing before the entity exists
- **WHEN** a Remote subscribes to an id, the driver then adds an entity with that id and updates it
- **THEN** the Remote receives `entity_change` for it

#### Scenario: A subscribed entity appears with attributes
- **WHEN** a Remote subscribed to an id and the driver adds an entity with that id and initial attributes
- **THEN** the Remote receives `entity_change` with those attributes

### Requirement: Only changes are sent
When an update changes the value of at least one attribute, the driver SHALL send one
`entity_change` event with exactly the changed attributes to every authenticated Remote that
subscribed to the entity and is not in standby. An update that changes nothing SHALL send
nothing.

#### Scenario: One of two attributes changes
- **WHEN** the driver updates two attributes of an entity and only one differs from the kept value
- **THEN** the subscribed Remote receives `entity_change` with that one attribute

#### Scenario: The same value again
- **WHEN** the driver updates an attribute with the value it already has
- **THEN** no event is sent

### Requirement: Remotes retrieve the entity states
The driver SHALL answer `get_entity_states` with an `entity_states` response that contains,
for every existing entity the Remote subscribed to, its id, type and all kept attributes.

#### Scenario: States of subscribed entities
- **WHEN** a Remote that subscribed to one of two entities sends `get_entity_states`
- **THEN** the response contains that entity with all its attributes and not the other

### Requirement: Changes during standby are delivered afterwards
The driver SHALL send no `entity_change` events to a Remote in standby. When the Remote sends
`exit_standby`, the driver SHALL send it one `entity_change` with all kept attributes for
every subscribed entity that changed meanwhile. A `get_entity_states` response SHALL count as
delivering them.

#### Scenario: A change during standby
- **WHEN** a subscribed entity changes twice while a Remote is in standby and the Remote then sends `exit_standby`
- **THEN** it receives no event during standby and one `entity_change` with the current attributes afterwards
