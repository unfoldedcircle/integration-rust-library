## ADDED Requirements

### Requirement: The media of a player can be cleared
A media player update SHALL be able to clear everything that describes the media in one call:
the position and its time, the duration, the title, artist, album and playlist, the media id
and type, and the images, each sent as `null`. The position with its time and the duration
SHALL also be clearable on their own. A cleared position SHALL get no time of receipt.

#### Scenario: The player stops
- **WHEN** the driver reports a media player update with the state `ON` and the media cleared
- **THEN** the `entity_change` has the state and `null` for every attribute that describes the media

#### Scenario: A live stream
- **WHEN** the driver clears the position of a media player that had one
- **THEN** the `entity_change` has `null` for `media_position` and `media_position_updated_at`
