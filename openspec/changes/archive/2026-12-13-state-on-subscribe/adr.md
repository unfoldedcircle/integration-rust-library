# ADR Review Manifest

## ADR Review Completed

- Date: 2026-12-13
- Reviewer: Claude Opus 5.5, for the maintainers
- Change: state-on-subscribe

## In-Force ADR Context Reviewed

- docs/adr/0001-adopt-openspec.md - the workflow this change follows.
- docs/adr/0002-tokio-tasks-and-channels-one-engine-owns-the-state.md - the session state stays in the engine's core.
- docs/adr/0005-one-entity-registry-the-library-owns-entity-state.md - the library decides when a Remote gets a state; "no state is lost or sent twice because of when a Remote subscribed" is what this change restores.
- docs/adr/0003, 0004, 0006, 0007, 0008, 0009, 0010 - not affected.

## Repository-Level ADRs Created

None.

## Notes
