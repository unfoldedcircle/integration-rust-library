# ADR 0005 — One entity registry; the library owns entity state and its delivery

|                |                                                                  |
| -------------- | ---------------------------------------------------------------- |
| **Status**     | Accepted                                                         |
| **Supersedes** | — (none)                                                         |
| **Date**       | 2026-12-11                                                       |
| **Deciders**   | integration-rust-library maintainers                             |
| **Related**    | change `entity-registry`                                         |

## Context

The Node.js and Python integration libraries keep two pools of entities: the available ones, and
the configured ones that a Remote subscribed to. The split leaks into every driver:

- An attribute update for an entity that is not in the configured pool is dropped, so a driver
  pushes the state again whenever a Remote subscribes.
- The configured pool is shared by all Remotes: one Remote's unsubscribe stops the updates for
  the others.
- An entity has to be in the available pool before a Remote subscribes to it. A driver whose
  entities appear after it connected to its hub races the Remote's reconnect.
- Nobody owns the state: updates are not compared with the previous value, and after standby the
  driver decides what to send again.

## Decision

The library keeps **one registry** of entities, which the driver may change at any time: add,
replace the definition, remove.

**The library owns entity state.** It keeps the latest attributes of every entity, accepts
updates regardless of connections and subscriptions, and compares each update with what it has.

**Subscriptions are per Remote** and are views onto the registry, not a second set of entities.
They may name entities that do not exist yet. What a Remote is sent, including what it missed in
standby, is decided by the library from the session's subscriptions and capabilities.

A driver therefore reports what its devices say, once, and never asks who is listening.

Alternatives considered:

- **The two pools of the existing libraries.** Rejected for the reasons above.
- **The driver owns the state and the library forwards events.** Rejected: every driver then
  re-implements caching, comparison, per-Remote delivery and the replay after standby.

## Consequences

**Positive**

- Entities can appear and disappear at runtime without special cases in the driver.
- No state is lost or sent twice because of when a Remote subscribed.
- Several Remotes are independent of each other.

**Negative / costs**

- The library holds the attributes of all entities in memory, also of those no Remote uses.
- A driver cannot suppress or reorder what is sent to a particular Remote.
- The kept state is the library's view: a driver that reports a wrong value has to correct it
  with another update.
