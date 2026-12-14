# Proposal

## Why

Two points of issue #24:

- **Clearing the media.** A media player update could not send `null`. When the media ends or the
  player has none, a driver could not clear the position, so the Remote kept the old position and
  time and counted on from them. The drivers also clear the title, artist, image and the other
  media attributes, field by field (the Home Assistant driver sends `null` for each). An SDK
  should do that in one call.
- **Error answers are not logged.** The engine turned a handler's error into the answer and logged
  nothing; only panics and timeouts were logged. To see later why a command failed, each driver
  had to log its own errors.

## What Changes

- `MediaPlayerUpdate::clear_media()` sends `null` for everything that describes the media;
  `clear_position()` and `clear_duration()` clear one part.
- The command lane logs an error answer of a handler with the entity, the command and the error:
  `CommandError::Failed` as a warning, any other answer at debug level.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `media-player`: clearing the media.
- `entity-commands`: error answers are logged.

## Impact

- Integration API: `null` for media attributes, as the Home Assistant driver sends it.
- Public API: three new methods on `MediaPlayerUpdate`. No new crates.
