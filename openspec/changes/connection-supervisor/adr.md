# ADR Review Manifest

## ADR Review Completed

- Date: 2026-12-11
- Reviewer: Claude Fable 5.2, for the maintainers
- Change: connection-supervisor

## In-Force ADR Context Reviewed

- docs/adr/0001-adopt-openspec.md - the workflow this change follows.
- docs/adr/0002-tokio-tasks-and-channels-one-engine-owns-the-state.md - the supervisor is a task of its own; the wake count is state of the engine, sent to the driver through the existing watch channel.
- docs/adr/0005-one-entity-registry-the-library-owns-entity-state.md - the supervisor only sets the connection of the device; what Remotes see of the entities stays with the registry.
- docs/adr/0003, 0004, 0006, 0007, 0008 - not affected.

## Repository-Level ADRs Created

None. The supervisor is a helper on top of the public `DeviceHandle`; a driver can replace it
with its own loop.

## Notes
