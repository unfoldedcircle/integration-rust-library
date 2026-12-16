# Architecture Decision Records

An **ADR** records _one_ architectural or engineering decision, its context, and its consequences —
so the reasoning survives the people who were in the room. When a future reader asks "why on earth
did we do it this way?", the answer is an ADR, not tribal memory.

These are the project's **durable** decisions. They sit outside `openspec/` on purpose: a change is
transient (it archives), a decision is not. The OpenSpec `spec-driven-with-adr` schema writes and
reviews them here — its `adr` step walks the `Supersedes:` links before each change's design to know
what is currently in force. See [docs/workflow.md](../workflow.md) and
[openspec/README.md](../../openspec/README.md).

## Conventions

- **Path & naming:** `docs/adr/NNNN-short-kebab-slug.md`, `NNNN` zero-padded, monotonic, never
  reused and never renamed after merge (they get linked).
- **One decision per record.** If it needs two decisions, it needs two ADRs.
- **Format:** title, a small status/date/supersedes header table, then Context / Decision /
  Consequences.
- **Immutable once accepted.** Don't edit a decided ADR's substance — record a **new** ADR whose
  `Status` is "accepted, supersedes ADR-NNNN" and whose `Supersedes:` field names the prior one;
  leave the old file frozen. ADRs are history.
- **Keep it short.** An ADR is 10–20 minutes of writing. If it is taking an afternoon, it is
  probably a change, not an ADR.

## Index

| ADR                            | Title                                                               | Status   |
| ------------------------------ | ------------------------------------------------------------------- | -------- |
| [0001](0001-adopt-openspec.md) | Adopt OpenSpec (`spec-driven-with-adr`) as the spec-driven workflow | Accepted |
| [0002](0002-tokio-tasks-and-channels-one-engine-owns-the-state.md) | Tokio tasks and channels; one engine task owns the state | Accepted |
| [0003](0003-typed-public-api-over-the-uc-api-wire-model.md) | The public API is the library's own, typed layer over the `uc_api` wire model | Accepted |
| [0004](0004-logging-with-tracing-messages-on-their-own-target.md) | Logging with `tracing`; message contents only on their own, redacted target | Accepted |
| [0005](0005-one-entity-registry-the-library-owns-entity-state.md) | One entity registry; the library owns entity state and its delivery | Accepted |
| [0006](0006-a-setup-flow-is-one-asynchronous-function.md) | The standard setup flow is a state machine of named steps; an own flow is one asynchronous function | Accepted |
| [0007](0007-tls-with-rustls-the-driver-installs-the-crypto-provider.md) | TLS with `rustls`; the driver installs the crypto provider | Accepted |
| [0008](0008-discovery-and-advertisement-go-through-providers.md) | Discovery goes through providers; the driver never names the implementation | Accepted |
| [0009](0009-texts-come-from-catalogs-in-icu-messageformat.md) | Texts for the user come from catalogs of ICU MessageFormat, never from code | Accepted |
| [0010](0010-the-device-state-is-the-drivers-not-a-devices.md) | The device state is the driver's; a device connection only affects its entities | Accepted |
| [0011](0011-artwork-is-a-reference-the-library-delivers-per-remote.md) | Artwork is a reference; the library decides how each Remote gets it | Accepted |
