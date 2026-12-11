# ADR Review Manifest

## ADR Review Completed

- Date: 2026-12-11
- Reviewer: Claude Fable 5.2, for the maintainers
- Change: device-lifecycle

## In-Force ADR Context Reviewed

- docs/adr/0001-adopt-openspec.md - the workflow this change follows.
- docs/adr/0002-tokio-tasks-and-channels-one-engine-owns-the-state.md - devices live in the engine's core; lanes are tasks that the engine reaches through bounded queues without awaiting.
- docs/adr/0003-typed-public-api-over-the-uc-api-wire-model.md - `DeviceConnection` and `Wanted` are the library's own types.
- docs/adr/0004-logging-with-tracing-messages-on-their-own-target.md - no message contents are logged.
- docs/adr/0005-one-entity-registry-the-library-owns-entity-state.md - availability of a device is an overlay on the kept attributes, decided by the library per Remote.

## Repository-Level ADRs Created

- None: no major durable architectural decisions were introduced by this change. Devices extend the registry of ADR 0005 and the task model of ADR 0002.

## Notes

