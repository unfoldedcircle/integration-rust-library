## MODIFIED Requirements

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
