# ADR Review Manifest

## ADR Review Completed

- Date: 2026-12-11
- Reviewer: Claude Fable 5.2, for the maintainers
- Change: translation-catalogs

## In-Force ADR Context Reviewed

- docs/adr/0001-adopt-openspec.md - the workflow this change follows.
- docs/adr/0003-typed-public-api-over-the-uc-api-wire-model.md - no type of the formatter is in the public API; a catalog gives the library's `Text`.
- docs/adr/0006-a-setup-flow-is-one-asynchronous-function.md - a flow takes its texts from a catalog and passes them where it passed literals.
- docs/adr/0002, 0004, 0005, 0007, 0008 - not affected.

## Repository-Level ADRs Created

- docs/adr/0009-texts-come-from-catalogs-in-icu-messageformat.md

## Notes

New dependency, approved by the maintainers with the raise of the minimum supported Rust
version to 1.92: `formatjs_icu_messageformat` 0.3 (BSD-3-Clause).
