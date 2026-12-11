# Proposal

## Why

A Remote counts the position of a playing media player on by itself, from the last
`media_position` it received. The library keeps the attributes of an entity and sends them
later as they were reported: in the answer to `get_entity_states` and to a Remote that wakes
up from standby. A position that was right when the driver reported it is then too old by
the time that passed, and the Remote shows a wrong position after each wake. The first
developer who moved drivers to the library reported it (issue #18): both drivers count the
position on themselves in every such send.

The same report (issue #19) names a second problem: the library sends only attributes that
changed, so `media_position` and `media_position_updated_at` can arrive one without the
other.

## What Changes

- When the library sends kept attributes of a media player that is playing, it sends the
  position counted on by the time since the driver reported it, at most the duration of the
  media. If the driver reports `media_position_updated_at`, the library sends the time of the
  send with it.
- `media_position` and `media_position_updated_at` are sent together when one of them
  changed and the entity has both.

Not in this change: serving artwork over HTTP on the port of the driver (issue #17), which
needs a decision on how to speak HTTP; sending the state of an entity when a Remote
subscribes (issue #18).

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `media-player`: the position a Remote receives is current.

## Impact

- Integration API: no new messages. Values of `media_position` and
  `media_position_updated_at` in `entity_states` and in the changes sent after standby
  differ from what the driver reported.
- No new crates.
- A driver that counted the position on itself can stop doing so; doing both is harmless,
  as the driver then reports a fresh position each time.
