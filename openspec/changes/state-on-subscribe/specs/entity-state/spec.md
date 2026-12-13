## MODIFIED Requirements

### Requirement: A new subscription delivers the current state
After the response to `subscribe_events`, the driver SHALL send the Remote one `entity_change`
with all kept attributes for every existing entity the request newly subscribed it to, once the
Remote has requested `get_entity_states` in its session. Before that request, a subscription
SHALL send no states: the response to it brings them.

#### Scenario: Subscribing to an entity that exists
- **WHEN** a Remote that requested the entity states subscribes to an existing entity with kept attributes
- **THEN** it receives the `result` response and then `entity_change` with those attributes

#### Scenario: Subscribing again
- **WHEN** a Remote subscribes to an entity it is subscribed to already
- **THEN** it receives the `result` response and no `entity_change`

#### Scenario: The start of a session
- **WHEN** a Remote subscribes to all entities and then requests the entity states
- **THEN** it receives no `entity_change` for the subscription, and the response contains the states
