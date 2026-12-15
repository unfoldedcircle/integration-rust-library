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
`entity_change` event with the changed attributes to every authenticated Remote that
subscribed to the entity and is not in standby. Attributes that are valid only together SHALL
be sent together: the value of a sensor with its unit, the position in the media of a media
player with the time it was updated. An update that changes nothing SHALL send nothing.

#### Scenario: One of two attributes changes
- **WHEN** the driver updates two attributes of an entity and only one differs from the kept value
- **THEN** the subscribed Remote receives `entity_change` with that one attribute

#### Scenario: The same value again
- **WHEN** the driver updates an attribute with the value it already has
- **THEN** no event is sent

#### Scenario: Only the unit of a sensor changes
- **WHEN** the driver updates the unit of a sensor and keeps its value
- **THEN** the subscribed Remote receives `entity_change` with the unit and the kept value

### Requirement: Remotes retrieve the entity states
The driver SHALL answer `get_entity_states` with an `entity_states` response that contains,
for every existing entity the Remote subscribed to, its id, type and all kept attributes.

#### Scenario: States of subscribed entities
- **WHEN** a Remote that subscribed to one of two entities sends `get_entity_states`
- **THEN** the response contains that entity with all its attributes and not the other

### Requirement: Changes during standby are delivered afterwards
The driver SHALL send no `entity_change` events to a Remote in standby. A Remote is in standby
from `enter_standby` until it sends `exit_standby`, `connect` or any request. When the standby
ends, the driver SHALL send the Remote one `entity_change` with all kept attributes for every
subscribed entity that changed meanwhile, with `state` `UNKNOWN` for an entity without a state.
A `get_entity_states` response SHALL count as delivering them.

#### Scenario: A change during standby
- **WHEN** a subscribed entity changes twice while a Remote is in standby and the Remote then sends `exit_standby`
- **THEN** it receives no event during standby and one `entity_change` with the current attributes afterwards

#### Scenario: A request after standby
- **WHEN** a Remote in standby sends a request without sending `exit_standby` first
- **THEN** it receives what it missed and the response, and later changes reach it as events

#### Scenario: The device came back during standby
- **WHEN** the device of a subscribed entity without a state is unreachable, the Remote enters standby, the device connects and the Remote sends `exit_standby`
- **THEN** it receives `entity_change` with `state` `UNKNOWN`

### Requirement: A new subscription delivers the current state
After the response to `subscribe_events`, the driver SHALL send the Remote one `entity_change`
with all kept attributes, and `state` `UNKNOWN` for an entity without a state, for every
existing entity the request newly subscribed it to, once the Remote has requested
`get_entity_states` in its session. Before that request, a subscription SHALL send no states:
the response to it brings them.

#### Scenario: Subscribing to an entity that exists
- **WHEN** a Remote that requested the entity states subscribes to an existing entity with kept attributes
- **THEN** it receives the `result` response and then `entity_change` with those attributes

#### Scenario: Subscribing to an entity without a state
- **WHEN** a Remote that requested the entity states subscribes to an existing entity that has no attributes
- **THEN** it receives the `result` response and then `entity_change` with `state` `UNKNOWN`

#### Scenario: Subscribing again
- **WHEN** a Remote subscribes to an entity it is subscribed to already
- **THEN** it receives the `result` response and no `entity_change`

#### Scenario: The start of a session
- **WHEN** a Remote subscribes to all entities and then requests the entity states
- **THEN** it receives no `entity_change` for the subscription, and the response contains the states
