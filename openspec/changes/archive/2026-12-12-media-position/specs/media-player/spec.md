# Spec Delta

## ADDED Requirements

### Requirement: A kept position is counted on while the media plays
When the driver sends attributes of a media player that it kept, in `entity_states` or in
the `entity_change` events after standby, and the state of the entity is `PLAYING`, it SHALL
send `media_position` increased by the whole seconds since the position, the state or
`media_position_updated_at` of the entity last changed, and at most `media_duration` if the
entity has one. The attributes the driver reported SHALL stay as they are.

#### Scenario: Entity states after a minute
- **WHEN** the driver reported `PLAYING` at position 100 and a Remote requests the entity states 60 seconds later
- **THEN** the response has `media_position` 160

#### Scenario: The media is paused
- **WHEN** the driver reported `PAUSED` at position 100 and a Remote requests the entity states 60 seconds later
- **THEN** the response has `media_position` 100

#### Scenario: The end of the media
- **WHEN** the driver reported `PLAYING` at position 100 of 120 seconds and a Remote wakes up 60 seconds later
- **THEN** the `entity_change` has `media_position` 120

### Requirement: A position that is counted on has the time of the send
When the driver sends a `media_position` that it counted on and the entity has
`media_position_updated_at`, it SHALL send the time of the send as
`media_position_updated_at`.

#### Scenario: A position with its time
- **WHEN** the driver reported `PLAYING` at position 100 with `media_position_updated_at` and a Remote requests the entity states 60 seconds later
- **THEN** the response has `media_position` 160 and the current time as `media_position_updated_at`

### Requirement: The position and its time are sent together
When the driver changes `media_position` or `media_position_updated_at` of a media player
that has both, the `entity_change` SHALL contain both.

#### Scenario: Only the time changed
- **WHEN** the driver reports the position 0 again with a new `media_position_updated_at`
- **THEN** the `entity_change` has `media_position` 0 and the new `media_position_updated_at`
