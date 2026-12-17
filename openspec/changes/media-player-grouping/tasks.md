# Tasks

## 1. Wire model

- [ ] 1.1 **Gate:** `uc_api` is released with the group model (api-model-rs#62). `Cargo.toml`: the new tag. Until then the implementation branch may use the commit of that pull request, and is not merged.

## 2. Library

- [x] 2.1 `src/entity/media_player.rs`: `MediaPlayerFeature::Grouping`, `GroupVolume` and `GroupMute`; `GroupMember` with rustdoc and a doctest; `MediaPlayerUpdate::group_members`, `group_candidates`, `group_volume` and `group_muted`; export in `src/entity/mod.rs`
- [x] 2.2 `src/entity/media_player.rs`: `MediaPlayerCommand::Join`, `Unjoin`, `UnjoinMembers`, `SetGroup` and the six group volume commands with rustdoc, parsed in `parse_command`
- [x] 2.3 Unit tests: the feature name; both attributes with and without names, and empty; 40 members sent as given; a name cut to 64 characters; `join` with two members; `unjoin` without and with members; `join` without members, with a text and with a list with a number refused; a fixed member; `set_group` with and without players, and refused without the list; the group volume attributes and commands, 101 refused
- [x] 2.4 `tests/kinds.rs` or `tests/commands.rs`: end to end with the Remote simulator, `join` reaches the handler and the group attributes arrive in `entity_change`

## 3. Docs and gates

- [x] 3.1 Book (`media-players.md`): a section on speaker groups with the rules that every affected player is updated, that a command can arrive at a player that follows a leader, that a permanent group does not list itself, and how a group volume can be calculated; `CHANGELOG.md`
- [x] 3.2 Gates

## Workflow follow-up

- Raise `INTEGRATION_API_VERSION` and add the group model to the contract test once the
  Integration API with speaker groups is tagged in core-api.

- Archive the change after its pull request has merged to `main`.
