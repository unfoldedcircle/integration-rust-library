# Proposal

## Why

The library counts on the kept position of a media player that plays, so that a Remote that
asks later or wakes up shows the right position (#36). Issue #18 found where the count differs
from what the Remote shows. The Remote counts from the reported position plus the time since
its `media_position_updated_at`, or since it received the position; a change of the state
without a new position continues from the position it shows. The library:

- counts with the monotonic clock, which stands still while the system is suspended, so the
  position after a standby of the Remote is behind;
- counts from when it received the report, not from the reported time;
- restarts the count from the reported position when only the state changes, so the time the
  media played before is lost;
- sends the time of the send with a position that grew by whole seconds, which moves the start
  of the media by up to one second.

## What Changes

- The count runs by the wall clock, and by the monotonic clock while the wall clock went back.
- The count starts at the `media_position_updated_at` that came with the position, if it can be
  read (RFC 3339), otherwise when the library received the position.
- A change of the state without a position or time continues from the position the media
  reached: counted on if it played, kept if not.
- A counted position is sent with its time: the start of the count plus the whole seconds.
- Docs: a new item at the same position needs a new time to be a report; the state change rule.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `media-player`: how a kept position is counted on, which time it is sent with, and what a
  change of the state does.

## Impact

- Integration API: no new messages.
- No new crates (the RFC 3339 reader is a few lines), no public API change.
- A driver that reports a past `media_position_updated_at` gets a position counted from that
  time, as the Remote shows it.
