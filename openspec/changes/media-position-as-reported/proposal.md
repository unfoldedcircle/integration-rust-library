# Proposal

## Why

Since #36 the library interpolates the kept `media_position` of a playing media player when it
sends it later (the `get_entity_states` response, the replay after standby, the state after
`subscribe_events`): it adds the seconds since the report, caps at the duration, and replaces
`media_position_updated_at` with the time of the send. The library changes values the driver
reported, which makes its output hard to predict. The Remote interpolates the position itself
from `media_position_updated_at`, so the kept pair, sent unchanged, is all it needs.

What the Remote does need is a time with each position. A driver that reports a new position
without `media_position_updated_at` leaves the Remote to count from when it received the
message, which is wrong for a position sent again later.

## What Changes

- **Removed:** the interpolation. The library sends `media_position` and
  `media_position_updated_at` as the driver reported them, also later.
- **Added:** a new `media_position` without `media_position_updated_at` gets the time the
  library received it as `media_position_updated_at`. A position equal to the kept one gets no
  new time: many drivers send it again with every update.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `media-player`: the requirements on counting the position are removed; a requirement on the
  added time is added.

## Impact

- Integration API: no new messages.
- No new crates, no public API change.
- A driver that reports a position without a time now sends `media_position_updated_at` too.
