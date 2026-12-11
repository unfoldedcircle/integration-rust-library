# ADR 0004 — Logging with `tracing`; message contents only on their own, redacted target

|                |                                                                  |
| -------------- | ---------------------------------------------------------------- |
| **Status**     | Accepted                                                         |
| **Supersedes** | — (none)                                                         |
| **Date**       | 2026-12-11                                                       |
| **Deciders**   | integration-rust-library maintainers                             |
| **Related**    | change `ws-server-core`                                          |

## Context

A driver serves several Remotes, setup flows and voice sessions at once, so a log line is only
useful with the connection, session or entity it belongs to. ucr-ws-client and the Home Assistant
driver use the `log` facade with hand-written `[id]` prefixes; the community
drivers use `tracing`. Messages contain secrets: auth tokens, and passwords and keys entered in
setup forms.

## Decision

The library logs through **`tracing`**. Context is carried by spans (connection, later setup,
voice session and command), not by formatting ids into messages.

**Message contents are logged only by message tracing**, on the target `ucr_integration::msg` at
debug level, selectable by direction and off by default. Traced messages are redacted: values of
secret keys and all setup values are replaced, long strings are shortened. Everywhere else only
message names, kinds, ids and sizes are logged.

Alternatives considered:

- **The `log` facade, as ucr-ws-client.** Rejected: no structured fields or spans; every line
  would format its ids by hand. Applications that only install a `log` logger still get the
  library's output through `tracing`'s `log` feature, and `tracing-log` brings ucr-ws-client's
  output into a `tracing` subscriber.

## Consequences

**Positive**

- Every log line of a connection carries its context without code at the call site.
- One switch and one target for message contents; a filter can address them precisely.
- Redaction is in one place.

**Negative / costs**

- The library and ucr-ws-client use different facades; a driver bridges them (the logging
  initialisation of a later change does it).
- Redaction is by key name, so a secret under an unexpected key outside setup data is not caught;
  the list of keys is extended when a message type is added.
