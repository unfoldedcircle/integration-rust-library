# ADR Review Manifest

## ADR Review Completed

- Date: 2026-12-11
- Reviewer: Claude Fable 5.2, for the maintainers
- Change: setup-scaffold

## In-Force ADR Context Reviewed

- docs/adr/0001-adopt-openspec.md - the workflow this change follows.
- docs/adr/0002-tokio-tasks-and-channels-one-engine-owns-the-state.md - the store tells the driver through a watch channel of the whole list; no queue that could fill.
- docs/adr/0006-a-setup-flow-is-one-asynchronous-function.md - the scaffold is such a function; the driver's parts are asynchronous functions that get the same context.
- docs/adr/0008-discovery-and-advertisement-go-through-providers.md - `DeviceSetup::discover` gets the context and with it the discovery of the integration.
- docs/adr/0003, 0004, 0005, 0007 - not affected.

## Repository-Level ADRs Created

None. The scaffold is one flow among others a driver can use.

## Notes
