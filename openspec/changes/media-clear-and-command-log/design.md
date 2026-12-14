# Design

## Context

Current State Analysis, measured at commit `ae81767` (`main`), paths relative to
`crates/ucr-integration/`:

- `MediaPlayerUpdate` (`src/entity/media_player.rs:341-547`) has a setter per attribute with a
  typed value; none sets `null`. Its doc says to clear a text with the empty string.
- The engine (`src/engine/core.rs:662-680`) keeps the attributes, sends what changed, and
  `position::stamp` (`src/engine/position.rs:21-36`) adds a time only to a numeric position.
- The lane (`src/entity/worker.rs:228-257`) logs a panic and a timeout of a handler; a returned
  `CommandError` goes to the engine without a log line.

## Goals / Non-Goals

**Goals:** clear the media in one call; see failed commands in the log.

**Non-Goals:** `null` for volume and muted, which the Integration API does not define.

## Decisions

### `clear_media` and two parts

`clear_media` sets `null` for the media attributes: position and its time, duration, title,
artist, album, playlist, id, type and the four images. State, volume, mute, source, sound mode,
repeat and shuffle describe the player, not the media, and stay. `clear_position` (always with
its time, as they are sent together) and `clear_duration` exist for a player that still has
media, such as a live stream. A later setter in the same update wins, as for every setter.

The engine needs no change: `null` is a value it keeps and compares like others, `stamp`
ignores it, and `keep_pair` sends the pair.

### The log level of error answers

`Failed` is a failure of the driver or its device and is logged as a warning. The other
answers (invalid parameter, unknown command, unavailable device, conflict) are part of normal
operation and are logged at debug level, so that a support log shows them without filling the
default log.

## Verification

- Unit test of the update: `clear_media`, `clear_position`, `clear_duration`, a value set after.
- Engine test: a cleared position is sent as `null` with a `null` time, is kept, and is not sent
  again.
- Lane test: an error answer is logged with the entity, the command and the error.
