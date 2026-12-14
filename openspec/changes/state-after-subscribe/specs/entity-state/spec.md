## ADDED Requirements

### Requirement: The states of a subscription are sent once more
When a subscription sends the states of entities as `entity_change`, the driver SHALL send the
then current state of each of them once more 1 second later, to a Remote that still subscribes
to the entity and is not in standby. A Remote that stores a newly configured entity only after
the response would otherwise drop the state and show the entity as unavailable.

#### Scenario: An entity added in the web configurator
- **WHEN** a Remote that read the states subscribes to an existing entity with the state `ON`
- **THEN** it receives `entity_change` with `ON` right after the response, and again 1 second later

#### Scenario: The state changed meanwhile
- **WHEN** the state changes to `OFF` within that second
- **THEN** the repeated `entity_change` has `OFF`

#### Scenario: Unsubscribed meanwhile
- **WHEN** the Remote unsubscribes from the entity within that second, or enters standby
- **THEN** the state is not sent again
