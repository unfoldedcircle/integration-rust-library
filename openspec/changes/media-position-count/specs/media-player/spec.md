## RENAMED Requirements

- FROM: `### Requirement: A position that is counted on has the time of the send`
- TO: `### Requirement: A position that is counted on has its own time`

## MODIFIED Requirements

### Requirement: A kept position is counted on while the media plays
When the driver sends attributes of a media player that it kept, in `entity_states` or in
the `entity_change` events after standby, and the state of the entity is `PLAYING`, it SHALL
send `media_position` increased by the whole seconds since the position was right, and at most
`media_duration` if the entity has one above 0. The position was right at the
`media_position_updated_at` that came with it, if it can be read as RFC 3339, otherwise when the
driver received it.

#### Scenario: Entity states after a minute
- **WHEN** the driver reported `PLAYING` at position 100 and a Remote requests the entity states 60 seconds later
- **THEN** the response has `media_position` 160

#### Scenario: The media is paused
- **WHEN** the driver reported `PAUSED` at position 100 and a Remote requests the entity states 60 seconds later
- **THEN** the response has `media_position` 100

#### Scenario: The end of the media
- **WHEN** the driver reported `PLAYING` at position 100 of 120 seconds and a Remote wakes up 60 seconds later
- **THEN** the `entity_change` has `media_position` 120

#### Scenario: A position measured earlier
- **WHEN** the driver reports `PLAYING` at position 100 with a `media_position_updated_at` 10 seconds ago and a Remote requests the entity states 50 seconds later
- **THEN** the response has `media_position` 160

### Requirement: A position that is counted on has its own time
When the driver sends a `media_position` that it counted on and the entity has
`media_position_updated_at`, it SHALL send as `media_position_updated_at` the time the position
was right plus the whole seconds it counted.

#### Scenario: A position with its time
- **WHEN** the driver reported `PLAYING` at position 100 with `media_position_updated_at` 10:00:00.250 and a Remote requests the entity states 60.7 seconds later
- **THEN** the response has `media_position` 160 and `media_position_updated_at` 10:01:00.250

## ADDED Requirements

### Requirement: The position is counted by the wall clock
The driver SHALL count the time since a position was right by the wall clock, and by a
monotonic clock while the wall clock is behind the time it received the position.

#### Scenario: The system was suspended
- **WHEN** the driver reported `PLAYING` at position 100 and the system is suspended for two minutes
- **THEN** a Remote that wakes up gets `media_position` 220

#### Scenario: The wall clock went back
- **WHEN** the driver reported `PLAYING` at position 100 and the wall clock is set back an hour 60 seconds later
- **THEN** a Remote that requests the entity states then gets `media_position` 160

### Requirement: A change of the state continues the position
When the state of a media player changes without a new `media_position` or
`media_position_updated_at`, the driver SHALL keep the position the media reached: counted on
to that moment if the state was `PLAYING`, unchanged otherwise. The count SHALL start again at
that moment.

#### Scenario: Buffering
- **WHEN** the driver reported `PLAYING` at position 100, reports only `BUFFERING` 30 seconds later, and a Remote requests the entity states 20 seconds after that
- **THEN** the response has `media_position` 130

#### Scenario: Playing again
- **WHEN** the driver reported `PAUSED` at position 50, reports only `PLAYING`, and a Remote requests the entity states 10 seconds later
- **THEN** the response has `media_position` 60
