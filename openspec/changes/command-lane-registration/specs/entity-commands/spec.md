## ADDED Requirements

### Requirement: Waiting commands of a removed entity are not executed
Commands that wait for the handler of an entity when the entity is removed SHALL be answered
with code 404, also when an entity with the same id was added since. They SHALL NOT reach the
handler of the new entity.

#### Scenario: Removed and added again
- **WHEN** commands for an entity of a device wait, the driver removes the entity and adds an entity with the same id
- **THEN** the waiting commands are answered with code 404 and the handler of the new entity does not receive them
