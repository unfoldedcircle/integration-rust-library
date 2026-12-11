# Tasks

Groups 1 and 2 touch disjoint files. Group 3 depends on both, group 4 on 3.

## 1. The kind (no I/O)

- [x] 1.1 `src/entity/media_player.rs`: the kind with features, device classes, options, states, update, commands; rustdoc with a doctest; unit tests for the definition JSON, every attribute of the update, every command including parameters, invalid parameters and simple commands

## 2. Media types (no I/O)

- [x] 2.1 `src/media.rs`: `MediaBrowser`, the requests, `Paging`, `MediaItem`, the results, the lenient request types and the response data; rustdoc with a doctest; unit tests for parsing (defaults, limits) and for the item and pagination JSON

## 3. Core, engine, public API

- [x] 3.1 `src/engine/core.rs`: browsable entities, the two requests, `Effect::Browse`, `Input::MediaFinished`; `src/protocol/outgoing.rs`: `media_browse`, `media_search`; unit tests, input → effects: browse and search dispatched with defaults and parameters, 404, 501, 400, each result and error
- [x] 3.2 `src/engine/mod.rs`: browsers per entity, the task per request (panic, deadline), the bound; `src/integration.rs` and `src/device.rs`: `add_media_player`; re-exports

## 4. End-to-end tests, documentation, gates

- [x] 4.1 `crates/ucr-integration/tests/media.rs`: a media player through the simulator: definition, typed and simple commands, browse, search, the failure cases, the bound
- [x] 4.2 `CHANGELOG.md` entry; README list updated
- [x] 4.3 Run the verification lines of `openspec/config.yaml` and `openspec validate --changes --strict`; all pass

## Workflow follow-up

- Archive the change after its pull request has merged to `main`.
