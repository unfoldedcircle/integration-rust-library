## MODIFIED Requirements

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
