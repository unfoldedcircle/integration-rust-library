## MODIFIED Requirements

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

### Requirement: Changes during standby are delivered afterwards
The driver SHALL send no `entity_change` events to a Remote in standby. A Remote is in standby
from `enter_standby` until it sends `exit_standby`, `connect` or any request. When the standby
ends, the driver SHALL send the Remote one `entity_change` with all kept attributes for every
subscribed entity that changed meanwhile. A `get_entity_states` response SHALL count as
delivering them.

#### Scenario: A change during standby
- **WHEN** a subscribed entity changes twice while a Remote is in standby and the Remote then sends `exit_standby`
- **THEN** it receives no event during standby and one `entity_change` with the current attributes afterwards

#### Scenario: A request after standby
- **WHEN** a Remote in standby sends a request without sending `exit_standby` first
- **THEN** it receives what it missed and the response, and later changes reach it as events

## ADDED Requirements

### Requirement: A new subscription delivers the current state
After the response to `subscribe_events`, the driver SHALL send the Remote one `entity_change`
with all kept attributes for every existing entity the request newly subscribed it to. For a
Remote in standby it SHALL deliver them when the standby ends.

#### Scenario: Subscribing to an entity that exists
- **WHEN** a Remote subscribes to an existing entity with kept attributes
- **THEN** it receives the `result` response and then `entity_change` with those attributes

#### Scenario: Subscribing again
- **WHEN** a Remote subscribes to an entity it is subscribed to already
- **THEN** it receives the `result` response and no `entity_change`
