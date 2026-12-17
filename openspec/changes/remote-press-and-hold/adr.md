# ADR Review Manifest

## ADR Review Completed

- Date: 2026-12-17
- Reviewer: Claude Opus 5.5, for the maintainers
- Change: remote-press-and-hold

## In-Force ADR Context Reviewed

- docs/adr/0002-tokio-tasks-and-channels-one-engine-owns-the-state.md - respected: the hold state lives in the engine's core; lanes get a ticket, no shared mutable state but the ticket's one-shot reason.
- docs/adr/0003-typed-public-api-over-the-uc-api-wire-model.md - respected: `Hold`, `Release` and `Stop` are typed commands; the wire names come from `uc_api` (`IntgRemoteFeature::StopSend`, `IntgRemoteCommand::StopSend`).
- docs/adr/0005-one-entity-registry-the-library-owns-entity-state.md - respected: the core reads the features of the entity from its registry.
- docs/adr/0001, 0004, 0006 to 0011 - not affected.

## Repository-Level ADRs Created

None.
