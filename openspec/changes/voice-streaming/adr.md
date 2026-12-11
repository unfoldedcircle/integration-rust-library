# ADR Review Manifest

## ADR Review Completed

- Date: 2026-12-11
- Reviewer: Claude Fable 5.2, for the maintainers
- Change: voice-streaming

## In-Force ADR Context Reviewed

- docs/adr/0001-adopt-openspec.md - the workflow this change follows.
- docs/adr/0002-tokio-tasks-and-channels-one-engine-owns-the-state.md - a session is a task with a bounded audio queue; the engine never awaits it.
- docs/adr/0003-typed-public-api-over-the-uc-api-wire-model.md - the audio format, profiles and errors are the library's own types; protobuf and events come from `uc_api`.
- docs/adr/0004-logging-with-tracing-messages-on-their-own-target.md - audio is never logged; traced binary frames show kind, session and size.
- docs/adr/0005-one-entity-registry-the-library-owns-entity-state.md - the voice assistant is an entity of the registry.
- docs/adr/0006-a-setup-flow-is-one-asynchronous-function.md - a voice session follows the same pattern: one asynchronous function per conversation.

## Repository-Level ADRs Created

- None: no major durable architectural decisions were introduced by this change.

## Notes

