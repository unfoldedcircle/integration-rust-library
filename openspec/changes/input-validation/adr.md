# ADR Review Manifest

## ADR Review Completed

- Date: 2026-12-12
- Reviewer: Claude Opus 5.5, for the maintainers
- Change: input-validation

## In-Force ADR Context Reviewed

- docs/adr/0001-adopt-openspec.md - the workflow this change follows.
- docs/adr/0002-tokio-tasks-and-channels-one-engine-owns-the-state.md - the guard tells the engine through its queue, never by waiting in a drop.
- docs/adr/0003-typed-public-api-over-the-uc-api-wire-model.md - the checks sit in the typed layer; `steps` of a setup number stays as `uc_api` has it.
- docs/adr/0008-discovery-and-advertisement-go-through-providers.md - the TXT record is cut before it reaches the mDNS daemon.
- docs/adr/0009-texts-come-from-catalogs-in-icu-messageformat.md - error and log texts are developer texts, not shown to users.
- docs/adr/0004, 0005, 0006, 0007, 0010 - not affected.

## Repository-Level ADRs Created

None.

## Notes

None.
