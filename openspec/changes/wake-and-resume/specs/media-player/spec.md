## MODIFIED Requirements

### Requirement: A new position without its time gets the time of receipt
When the driver reports a `media_position` of a media player without
`media_position_updated_at`, and the position differs from the kept one or the update changes
`state`, it SHALL send the time it received the position as `media_position_updated_at`, in
ISO 8601 with milliseconds in UTC. A position equal to the kept one with the same state SHALL
get no new time.

#### Scenario: A new position
- **WHEN** the driver reports `media_position` 0 without a time while the kept position is 100
- **THEN** the `entity_change` has `media_position` 0 and the time of receipt as `media_position_updated_at`

#### Scenario: The same position
- **WHEN** the driver reports `media_position` 100 without a time and a new volume while the kept position is 100
- **THEN** the `entity_change` has the volume only

#### Scenario: Resumed where it paused
- **WHEN** the driver reports `state` `PLAYING` and `media_position` 100 without a time while the kept state is `PAUSED` and the kept position is 100
- **THEN** the `entity_change` has the state, `media_position` 100 and the time of receipt as `media_position_updated_at`
