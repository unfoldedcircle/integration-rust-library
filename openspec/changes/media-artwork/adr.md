# ADR Review Manifest

## ADR Review Completed

- Date: 2026-12-16
- Reviewer: Claude Fable 5.2, for the maintainers
- Change: media-artwork

## In-Force ADR Context Reviewed

- docs/adr/0001-adopt-openspec.md - the workflow this change follows.
- docs/adr/0002-tokio-tasks-and-channels-one-engine-owns-the-state.md - the engine only completes a string; downloads, files and decoding are outside it.
- docs/adr/0003-typed-public-api-over-the-uc-api-wire-model.md - the types are the library's own; no type of `reqwest`, `hyper`, `image` or `url` is in the public API.
- docs/adr/0004-logging-with-tracing-messages-on-their-own-target.md - sources are logged without user information, query and headers.
- docs/adr/0005-one-entity-registry-the-library-owns-entity-state.md - the registry keeps the reference; what a Remote is sent is decided per session.
- docs/adr/0007-tls-with-rustls-the-driver-installs-the-crypto-provider.md - downloads use the provider the driver installed.
- docs/adr/0006, 0008, 0009, 0010 - not affected.

## Repository-Level ADRs Created

- docs/adr/0011-artwork-is-a-reference-the-library-delivers-per-remote.md - artwork is an opaque reference, delivered per Remote, by default as a URL on the WebSocket port.

## Notes

- ADR 0011 belongs to this proposal: it is accepted when the proposal is merged.
