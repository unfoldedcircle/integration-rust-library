# ADR Review Manifest

## ADR Review Completed

- Date: 2026-12-11
- Reviewer: Claude Fable 5.2, for the maintainers
- Change: setup-flow

## In-Force ADR Context Reviewed

- docs/adr/0001-adopt-openspec.md - the workflow this change follows.
- docs/adr/0002-tokio-tasks-and-channels-one-engine-owns-the-state.md - the flow runs in a task of its own; the core decides what is sent; the engine reaches the flow through a bounded queue.
- docs/adr/0003-typed-public-api-over-the-uc-api-wire-model.md - pages are built with the library's types and converted to the `uc_api` pages.
- docs/adr/0004-logging-with-tracing-messages-on-their-own-target.md - setup values are never logged; `InputValues` hides them in `Debug`.
- docs/adr/0005-one-entity-registry-the-library-owns-entity-state.md - not affected.

## Repository-Level ADRs Created

- docs/adr/0006-a-setup-flow-is-one-asynchronous-function.md - a setup is one asynchronous function; the library carries the conversation.

## Notes

The decision was taken with the architecture plan; this change implements it.
