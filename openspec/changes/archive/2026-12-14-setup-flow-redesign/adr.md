# ADR Review Manifest

## ADR Review Completed

- Date: 2026-12-14
- Reviewer: Claude Opus 5.5, for the maintainers
- Change: setup-flow-redesign

## In-Force ADR Context Reviewed

- docs/adr/0001-adopt-openspec.md - the workflow this change follows.
- docs/adr/0002-tokio-tasks-and-channels-one-engine-owns-the-state.md - the setup still runs in its own task and talks to the engine over channels; the frame is local to that task.
- docs/adr/0003-typed-public-api-over-the-uc-api-wire-model.md - `SetupUi`, `Search` and `MenuAction` are typed library types; no wire types in the driver API.
- docs/adr/0004-logging-with-tracing-messages-on-their-own-target.md - the steps are logged with `tracing`; values of setup fields are not logged.
- docs/adr/0006-a-setup-flow-is-one-asynchronous-function.md - changed in place by this change, see below.
- docs/adr/0008-discovery-and-advertisement-go-through-providers.md - `Search::discovery` and `SetupUi::discovery` give the provider, not an implementation.
- docs/adr/0009-texts-come-from-catalogs-in-icu-messageformat.md - the library pages keep their catalog texts; `SetupUi::text` and `format` read the driver's catalog.
- docs/adr/0010-the-device-state-is-the-drivers-not-a-devices.md - the standard flow stores devices; the running driver follows the store, as before.
- docs/adr/0005, 0007 - not affected.

## Repository-Level ADRs Created

- None. docs/adr/0006-a-setup-flow-is-one-asynchronous-function.md is changed in place: the standard flow is a state machine of named steps on `rust-fsm`, with library pages, declared pages and conversations; an own flow stays one asynchronous function.

## Notes

- The schema and docs/adr/README.md say an accepted ADR is never edited. The maintainer decided on 2026-12-14 that until the first release ADRs are changed in place, to have a clean set at the release. The file name stays, because archived changes link to it.
