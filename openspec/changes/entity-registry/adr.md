# ADR Review Manifest

## ADR Review Completed

- Date: 2026-12-11
- Reviewer: Claude Fable 5.2, for the maintainers
- Change: entity-registry

## In-Force ADR Context Reviewed

- docs/adr/0001-adopt-openspec.md - the workflow this change follows.
- docs/adr/0002-tokio-tasks-and-channels-one-engine-owns-the-state.md - the registry lives in the engine's core; handlers run in worker tasks, never on the engine.
- docs/adr/0003-typed-public-api-over-the-uc-api-wire-model.md - the entity kinds have their own enums, named through the `uc_api` enums; local wire types where `uc_api` is closed.
- docs/adr/0004-logging-with-tracing-messages-on-their-own-target.md - attribute values and command parameters are not logged outside message tracing.

## Repository-Level ADRs Created

- docs/adr/0005-one-entity-registry-the-library-owns-entity-state.md - one registry instead of available and configured pools; the library keeps attributes and decides per Remote what is sent.

## Notes

The decision was taken with the architecture plan; this change implements it.
