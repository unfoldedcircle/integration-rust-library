# ADR Review Manifest

## ADR Review Completed

- Date: 2026-12-11
- Reviewer: Claude Fable 5.2, for the maintainers
- Change: ws-server-core

## In-Force ADR Context Reviewed

- docs/adr/0001-adopt-openspec.md - the workflow this change follows; no constraint on the design.

## Repository-Level ADRs Created

- docs/adr/0002-tokio-tasks-and-channels-one-engine-owns-the-state.md - Tokio and tokio-tungstenite only; one engine task owns all state and is driven through bounded channels.
- docs/adr/0003-typed-public-api-over-the-uc-api-wire-model.md - `uc_api` is the wire model; the public API consists of the library's own typed types.
- docs/adr/0004-logging-with-tracing-messages-on-their-own-target.md - logging with `tracing` spans; message contents only on `ucr_integration::msg`, redacted.

## Notes

The three decisions were taken with the architecture plan before this change; this change is the
first that implements them, so it records them.
