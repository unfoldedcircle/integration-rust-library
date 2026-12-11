# ADR 0008 — Discovery goes through providers; the driver never names the implementation

|                |                                      |
| -------------- | ------------------------------------ |
| **Status**     | Accepted                             |
| **Supersedes** | — (none)                             |
| **Date**       | 2026-12-11                           |
| **Deciders**   | integration-rust-library maintainers |
| **Related**    | change `device-discovery`            |

## Context

A driver finds its devices with mDNS. Which implementation is right depends on where the
driver runs: the avahi daemon on the Remote and on Linux, an mDNS implementation in the
process elsewhere, and in future the Remote itself through the Integration API. A driver that
calls an mDNS crate directly has to be changed for each of them.

## Decision

**Discovery is done by a provider behind a public trait.** A driver describes what it looks
for with a declarative query and gets services; it never names an implementation. The library
tries its providers in order: the avahi daemon through the `avahi-browse` tool, then mDNS in
the process with the `mdns-sd` crate. A driver can set its own provider.

**Discovery is obtained from the integration**, not constructed by the driver, so that a
provider that needs the connection to a Remote can be added without changing drivers.

**No type of an mDNS crate is in the public API.**

**The advertisement of the driver follows the same rule when it gets a second
implementation.** Today it uses `mdns-sd` and its public interface is a switch; another
advertiser is added as a setter next to the switch.

Alternatives considered:

- **The `mdns-sd` crate only.** Rejected: a second mDNS implementation next to avahi on the
  Remote, and no place for discovery by the Remote.
- **Avahi over D-Bus.** Rejected for now: a new dependency, and D-Bus is probably not
  reachable in the sandbox of the Remote. It can become a provider.
- **Linking the avahi client library.** Rejected: it needs `unsafe`, which the library forbids.

## Consequences

**Positive**

- Drivers do not change when the Remote takes discovery over.
- A driver can bring its own source, and tests use a scripted one.

**Negative / costs**

- The first provider depends on a tool being installed; the fallback covers its absence.
- Providers report only what all of them can: name, host, port, addresses and properties.
