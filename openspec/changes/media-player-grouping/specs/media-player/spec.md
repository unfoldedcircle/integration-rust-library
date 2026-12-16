## ADDED Requirements

### Requirement: A group of players is reported with typed values
A driver SHALL be able to define a media player with the feature `grouping` and to report the
players grouped with it and the players it can be grouped with, each with an entity id and an
optional name. They SHALL be sent as the attributes `group_members` and `group_candidates`: lists
of objects with `entity_id` and, if set, `name`, in the order given.

#### Scenario: A group of two players
- **WHEN** a driver reports the group members living room with the name `Living room` and kitchen without a name
- **THEN** the attribute `group_members` is `[{"entity_id": "living_room", "name": "Living room"}, {"entity_id": "kitchen"}]`

#### Scenario: A player that is not grouped
- **WHEN** a driver reports no group members
- **THEN** the attribute `group_members` is `[]`

#### Scenario: The feature
- **WHEN** a driver defines a media player with the grouping feature
- **THEN** its definition has the feature `grouping`

### Requirement: Group commands arrive typed
The handler of a media player SHALL receive `join` as the command to group the players of
`group_members` with the player, `unjoin` without `group_members` as the command that the player
leaves its group, and `unjoin` with `group_members` as the command to remove those players from
the group of the player. `group_members` SHALL be a list of texts; any other value, and a `join`
without it, SHALL be answered with code 400. The number of players SHALL NOT be checked.

#### Scenario: Joining two players
- **WHEN** a Remote sends `join` with `group_members: ["kitchen", "bedroom"]` for a media player
- **THEN** the handler receives the command to group kitchen and bedroom with the player

#### Scenario: The player leaves its group
- **WHEN** a Remote sends `unjoin` without parameters
- **THEN** the handler receives the command that the player leaves its group

#### Scenario: Removing a member
- **WHEN** a Remote sends `unjoin` with `group_members: ["bedroom"]`
- **THEN** the handler receives the command to remove bedroom from the group of the player

#### Scenario: A join without members
- **WHEN** a Remote sends `join` without `group_members`
- **THEN** it receives `result` with code 400 and the handler is not called

#### Scenario: A member list of the wrong type
- **WHEN** a Remote sends `join` with `group_members: "kitchen"`
- **THEN** it receives `result` with code 400 and the handler is not called

### Requirement: Group lists are sent as the driver gives them
The driver SHALL send all group members and group candidates the driver reported, without a
limit on the number of players. That limit is the Remote's. The driver SHALL send at most 64
characters of the name of a player, and SHALL NOT send an empty name.

#### Scenario: Many members
- **WHEN** a driver reports 40 group members
- **THEN** the attribute `group_members` has the 40 members

#### Scenario: A long name
- **WHEN** a driver reports a group member with a name of 100 characters
- **THEN** the name of the member has the first 64 characters
