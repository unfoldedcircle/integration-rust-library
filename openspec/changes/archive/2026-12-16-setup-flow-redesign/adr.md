# ADR Review Manifest

## ADR Review Completed

- Date: 2026-12-16
- Reviewer: Claude Opus 5.5, for the maintainers
- Change: setup-flow-redesign

## In-Force ADR Context Reviewed

- docs/adr/0006-a-setup-flow-is-one-asynchronous-function.md - respected: `SetupFlow` stays; the standard flow is one flow on the library's runner. Only `first_page_fields` goes.
- docs/adr/0009-texts-come-from-catalogs-in-icu-messageformat.md - respected: the new pages' texts come from the catalogs, in every language.
- docs/adr/0003-typed-public-api-over-the-uc-api-wire-model.md - respected: the intro page stays a typed `Form` or the driver's JSON.
- docs/adr/0001, 0002, 0004, 0005, 0007, 0008, 0010 - not affected.

## Repository-Level ADRs Created

None. The decisions are specific to the standard flow and are in `design.md`.
