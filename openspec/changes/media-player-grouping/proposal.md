# Proposal

## Why

Users expect to group speakers for synchronous playback from the Remote, as multi-room audio
systems and Home Assistant allow. The Integration API gets speaker groups for the media player
(<https://github.com/unfoldedcircle/core-api/pull/123>, a draft), and a driver written with this
library cannot report a group or receive the group commands.

**Gate:** the names come from `uc_api`. The change needs a release of it with the group model
(<https://github.com/unfoldedcircle/api-model-rs/pull/62>), and the contract of the draft above
may still change before it is merged.

## What Changes

- `MediaPlayerFeature::Grouping`.
- `GroupMember`: a player of a group, with an entity id and an optional fallback name, which a
  Remote shows for a player that is not configured on it.
- `MediaPlayerUpdate::group_members` and `group_candidates` set the players grouped with a
  player and the players it can be grouped with.
- `MediaPlayerCommand::Join`, `Unjoin` and `UnjoinMembers` are the typed group commands.
- `uc_api` is updated from `v0.24.0` to the release with the group model.

The model only. Helpers which build on it (names from the entities of the driver, a group change
reported for every affected player) are a later change, once the contract is agreed.

Integration API: no new message. The feature is part of `available_entities`, the attributes of
`entity_change` and `entity_states`, the commands arrive with `entity_command`. They belong to
the Integration API 0.22.0 of the draft. A Remote with an older version ignores the feature and
the attributes with a warning in its log and never sends the commands; the driver needs no check.

No new dependency.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `media-player`: a group is reported with typed values and within the limits of the API; the
  group commands arrive typed.

## Impact

- New public API, additive. `MediaPlayerFeature` and `MediaPlayerCommand` are `non_exhaustive`,
  so the new variants break no driver.
- `Cargo.toml`: the `uc_api` tag.
- Book (`media-players.md`) and `CHANGELOG.md`.
