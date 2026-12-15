# Tasks

## 1. Wire model

- [ ] 1.1 **Gate:** `uc_api` is released with the group model (api-model-rs#62). `Cargo.toml`: the new tag. Until then the implementation branch may use the commit of that pull request, and is not merged.

## 2. Library

- [ ] 2.1 `src/entity/media_player.rs`: `MediaPlayerFeature::Grouping`; `GroupMember` with rustdoc and a doctest; `MediaPlayerUpdate::group_members` and `group_candidates` with the bounds of the design; export in `src/entity/mod.rs`
- [ ] 2.2 `src/entity/media_player.rs`: `MediaPlayerCommand::Join`, `Unjoin`, `UnjoinMembers` with rustdoc, parsed in `parse_command`
- [ ] 2.3 Unit tests: the feature name; both attributes with and without names, and empty; 40 members cut to 32 and 70 candidates to 64; a name of 100 characters cut to 64; a member with an empty id and an empty name left out; `join` with two members; `unjoin` without and with members; `join` without members, with an empty list, a text, a list with a number, an empty text and 33 members refused; `unjoin` with an empty list refused
- [ ] 2.4 `tests/kinds.rs` or `tests/commands.rs`: end to end with the Remote simulator, `join` reaches the handler and the group attributes arrive in `entity_change`

## 3. Docs and gates

- [ ] 3.1 Book (`media-players.md`): a section on speaker groups with the rule that every affected player is updated; `CHANGELOG.md`
- [ ] 3.2 Gates

## Workflow follow-up

- Archive the change after its pull request has merged to `main`.
