## MODIFIED Requirements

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
