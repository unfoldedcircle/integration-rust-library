# ADR Review Manifest

## ADR Review Completed

- Date: 2026-12-11
- Reviewer: Claude Fable 5.2, for the maintainers
- Change: runtime-services

## In-Force ADR Context Reviewed

- docs/adr/0001-adopt-openspec.md - the workflow this change follows.
- docs/adr/0002-tokio-tasks-and-channels-one-engine-owns-the-state.md - blocking file I/O runs in `spawn_blocking`, never on the engine.
- docs/adr/0003-typed-public-api-over-the-uc-api-wire-model.md - not affected.
- docs/adr/0004-logging-with-tracing-messages-on-their-own-target.md - the log setup is a `tracing` subscriber and bridges the `log` facade, as that ADR anticipates.
- docs/adr/0005-one-entity-registry-the-library-owns-entity-state.md - not affected.
- docs/adr/0006-a-setup-flow-is-one-asynchronous-function.md - not affected.

## Repository-Level ADRs Created

- None: no major durable architectural decisions were introduced by this change.

## Notes

