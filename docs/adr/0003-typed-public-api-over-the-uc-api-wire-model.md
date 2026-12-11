# ADR 0003 — The public API is the library's own, typed layer over the `uc_api` wire model

|                |                                                                  |
| -------------- | ---------------------------------------------------------------- |
| **Status**     | Accepted                                                         |
| **Supersedes** | — (none)                                                         |
| **Date**       | 2026-12-11                                                       |
| **Deciders**   | integration-rust-library maintainers                             |
| **Related**    | change `ws-server-core`; <https://github.com/unfoldedcircle/api-model-rs> |

## Context

`uc_api` (api-model-rs) models the messages of the Core API and the Integration API and is what
the existing Rust drivers use. For a driver developer it is loosely typed: entity
features are strings, attributes and command parameters are JSON maps, language texts are hash
maps, every struct field is public, enums are exhaustive and closed (an unknown entity type fails
to parse), and it contains Core-only types. It is distributed by git tag, not on crates.io.

## Decision

`uc_api` is the **wire model**: messages are parsed into and serialized from its types, and its
name enums for messages, features, attributes and commands are the single source of those names.

The **public API** of the library consists of the library's own types (builders, typed entity
definitions, typed attribute updates, typed commands, `Text`, `DeviceState`, …) that convert to
and from the wire model. `uc_api` types do not appear in public signatures, except in an escape
hatch that is documented as following `uc_api`'s versioning.

What the wire model lacks is fixed in api-model-rs; until a fix is released the library carries a
small local type.

Alternatives considered:

- **An own model crate in this workspace.** Rejected: about 3,000 lines that would have to be kept
  in step with api-model-rs by hand.
- **Re-exporting `uc_api` as the public API.** Rejected: drivers would keep working with strings
  and JSON maps, and every `uc_api` change would be a breaking change of the library.

## Consequences

**Positive**

- One definition of the wire format across the Remote, the drivers and the library.
- The public API can be typed, non-exhaustive and stable independently of `uc_api` releases.

**Negative / costs**

- Conversion code between the two layers, per entity type.
- The library is a git-tag dependency for drivers and cannot be published to crates.io until
  `uc_api` is.
- `uc_api` brings dependencies the library does not need itself (validator, regex, chrono).
