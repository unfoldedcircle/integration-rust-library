## ADDED Requirements

### Requirement: A group of players is reported with typed values
A driver SHALL be able to define a media player with the feature `grouping` and to report the
players grouped with it and the players it can be grouped with, each with an entity id and an
optional name, and to mark a member that cannot be removed. They SHALL be sent as the attributes
`group_members` and `group_candidates`: lists of objects with `entity_id` and, if set, `name` and
`fixed`, in the order given. The library SHALL NOT add the player itself to a list.

#### Scenario: A group of two players
- **WHEN** a driver reports the group members living room with the name `Living room` and kitchen without a name
- **THEN** the attribute `group_members` is `[{"entity_id": "living_room", "name": "Living room"}, {"entity_id": "kitchen"}]`

#### Scenario: A player that is not grouped
- **WHEN** a driver reports no group members
- **THEN** the attribute `group_members` is `[]`

#### Scenario: A member that cannot be removed
- **WHEN** a driver reports the group member kitchen as fixed
- **THEN** the attribute `group_members` is `[{"entity_id": "kitchen", "fixed": true}]`

#### Scenario: The feature
- **WHEN** a driver defines a media player with the grouping feature
- **THEN** its definition has the feature `grouping`

### Requirement: The volume of a group is reported and controlled with typed values
A driver SHALL be able to define a media player with the features `group_volume` and `group_mute`
and to report the volume and the mute state of the whole group as the attributes `group_volume` and
`group_muted`. The handler SHALL receive `group_volume`, `group_volume_up`, `group_volume_down`,
`group_mute`, `group_unmute` and `group_mute_toggle` as commands of their own. The parameter `volume`
of `group_volume` SHALL be checked like the one of `volume`.

#### Scenario: Reporting the group volume
- **WHEN** a driver reports the group volume 40 and that the group is not muted
- **THEN** the attributes are `group_volume` 40 and `group_muted` false

#### Scenario: Setting the group volume
- **WHEN** a Remote sends `group_volume` with `volume: 40`
- **THEN** the handler receives the command to set the group volume to 40, and not the one for the volume of the player

#### Scenario: A group volume out of range
- **WHEN** a Remote sends `group_volume` with `volume: 101`
- **THEN** it receives `result` with code 400 and the handler is not called

### Requirement: Group commands arrive typed
The handler of a media player SHALL receive `join` as the command to add the players of
`group_members` to the group of the player, `unjoin` without `group_members` as the command that
the player leaves its group, `unjoin` with `group_members` as the command to remove those players,
and `set_group` as the command to make the group consist of the player and those players.

#### Scenario: Joining two players
- **WHEN** a Remote sends `join` with `group_members: ["kitchen", "bedroom"]` for a media player
- **THEN** the handler receives the command to group kitchen and bedroom with the player

#### Scenario: The player leaves its group
- **WHEN** a Remote sends `unjoin` without parameters
- **THEN** the handler receives the command that the player leaves its group

#### Scenario: Removing a member
- **WHEN** a Remote sends `unjoin` with `group_members: ["bedroom"]`
- **THEN** the handler receives the command to remove bedroom from the group of the player

#### Scenario: Setting the group
- **WHEN** a Remote sends `set_group` with `group_members: ["kitchen"]`
- **THEN** the handler receives the command to make the group consist of the player and kitchen

#### Scenario: Playing alone
- **WHEN** a Remote sends `set_group` with `group_members: []`
- **THEN** the handler receives the command to set the group without other players

### Requirement: The members of a group command are a list of texts
A `join`, `unjoin` or `set_group` with a `group_members` that is not a list of texts, and a `join`
or `set_group` without it, SHALL be answered with code 400. The number of players SHALL NOT be
checked.

#### Scenario: A set_group without members
- **WHEN** a Remote sends `set_group` without `group_members`
- **THEN** it receives `result` with code 400 and the handler is not called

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
