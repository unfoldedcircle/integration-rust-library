## ADDED Requirements

### Requirement: The handle of a removed entity changes nothing
A handle of a removed entity SHALL update, redefine and remove nothing, also when an entity
with the same id was added since. Its redefine SHALL fail with an error that names the id as an
unknown entity.

#### Scenario: An old handle after the entity was added again
- **WHEN** the driver removes the entity `a`, adds `a` again with the state `OFF`, and reports `ON` through the old handle
- **THEN** the Remote receives nothing, and the entity states have `OFF`
