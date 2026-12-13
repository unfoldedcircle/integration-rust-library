## REMOVED Requirements

### Requirement: A kept position is counted on while the media plays
**Reason**: The library must not change values the driver reported; the Remote counts on from `media_position_updated_at`.
**Migration**: None for drivers. Report `media_position_updated_at` with the position if the device gives it.

### Requirement: A position that is counted on has the time of the send
**Reason**: The library no longer counts the position on.
**Migration**: None.

## ADDED Requirements

### Requirement: A new position without its time gets the time of receipt
When the driver reports a `media_position` of a media player that differs from the kept one,
without `media_position_updated_at`, it SHALL send the time it received the position as
`media_position_updated_at`, in ISO 8601 with milliseconds in UTC. A position equal to the kept
one SHALL get no new time.

#### Scenario: A new position
- **WHEN** the driver reports `media_position` 0 without a time while the kept position is 100
- **THEN** the `entity_change` has `media_position` 0 and the time of receipt as `media_position_updated_at`

#### Scenario: The same position
- **WHEN** the driver reports `media_position` 100 without a time and a new volume while the kept position is 100
- **THEN** the `entity_change` has the volume only

### Requirement: The position is sent as reported
The driver SHALL send `media_position` and `media_position_updated_at` as the driver code
reported them, also in `entity_states` and in the `entity_change` events sent later.

#### Scenario: Entity states later
- **WHEN** the driver reported `PLAYING` at position 100 with a time and a Remote requests the entity states 10 minutes later
- **THEN** the response has `media_position` 100 and the reported time
