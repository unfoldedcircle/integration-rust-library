# ADR 0002 — Tokio tasks and channels; one engine task owns the state

|                |                                                                  |
| -------------- | ---------------------------------------------------------------- |
| **Status**     | Accepted                                                         |
| **Supersedes** | — (none)                                                         |
| **Date**       | 2026-12-11                                                       |
| **Deciders**   | integration-rust-library maintainers                             |
| **Related**    | change `ws-server-core`                                          |

## Context

The existing Rust drivers (Home Assistant, Denon/Marantz, Apple TV) are built on Actix actors with
actix-web. The actor framework brings its own runtime conventions, message and `ResponseFuture`
boilerplate, and a second WebSocket stack next to the tokio-tungstenite one that ucr-ws-client
uses for device connections. The library has to keep sessions, entities, setup flows and voice
sessions consistent while several Remotes and many driver tasks act on them concurrently.

## Decision

The library is built on Tokio and tokio-tungstenite only; Actix is not used.

All library state is owned by **one engine task**. Connections, handles and driver callbacks talk
to it through bounded channels and never share state with it. The engine's logic is a plain
struct that maps an input to a list of effects, with no I/O and no clock; a thin Tokio loop feeds
it and applies the effects. The engine never awaits a Remote or a driver callback.

Alternatives considered:

- **Actix actors.** Rejected: a requirement of the project, for the reasons above.
- **Shared state behind `Arc<Mutex<…>>`.** Rejected: correctness then depends on lock ordering
  across subsystems, and the logic cannot be tested without sockets.
- **An actor crate on Tokio (ractor, kameo).** Rejected: one owner task and a few channels need no
  framework, and a dependency would shape the public API.

## Consequences

**Positive**

- No data races by construction and no locks held across an `await`.
- The protocol logic is unit-tested as input → effects, deterministically.
- One WebSocket stack and one runtime, shared with ucr-ws-client.

**Negative / costs**

- Everything that needs state is a message to the engine, so reads from driver code are
  asynchronous.
- The engine is a single point of throughput. It must stay free of I/O and of driver code, and
  every queue into and out of it must be bounded.
