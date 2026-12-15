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

### Requirement: Group lists are sent within the limits of the API
The driver SHALL send at most 32 group members and 64 group candidates, the first ones given,
and a name of at most 64 characters, cut to 64. It SHALL leave out a player with an empty
entity id and an empty name, and log a warning for each list it shortens and each player it
changes or leaves out. Lengths count characters.

#### Scenario: Too many members
- **WHEN** a driver reports 40 group members
- **THEN** the attribute `group_members` has the first 32 and a warning is logged

#### Scenario: A name that is too long
- **WHEN** a driver reports a member with a name of 100 characters
- **THEN** the member is sent with the first 64 characters of the name

#### Scenario: A member without an id
- **WHEN** a driver reports a member with an empty entity id
- **THEN** the attribute has the other members only

### Requirement: Group commands arrive typed
The handler of a media player SHALL receive `join` as the command to group the players of
`group_members` with the player, `unjoin` without `group_members` as the command that the player
leaves its group, and `unjoin` with `group_members` as the command to remove those players from
the group of the player. `group_members` SHALL be a list of 1 to 32 texts that are not empty;
any other value, and a `join` without it, SHALL be answered with code 400.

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
- **WHEN** a Remote sends `join` without `group_members`, or with an empty list
- **THEN** it receives `result` with code 400 and the handler is not called

#### Scenario: Too many members
- **WHEN** a Remote sends `join` with 33 group members
- **THEN** it receives `result` with code 400 and the handler is not called
