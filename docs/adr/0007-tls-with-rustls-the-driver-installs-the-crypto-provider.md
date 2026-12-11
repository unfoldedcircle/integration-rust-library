# ADR 0007 — TLS with `rustls`; the driver installs the crypto provider

|                |                                      |
| -------------- | ------------------------------------ |
| **Status**     | Accepted                             |
| **Supersedes** | — (none)                             |
| **Date**       | 2026-12-11                           |
| **Deciders**   | integration-rust-library maintainers |
| **Related**    | change `tls-listener`                |

## Context

A driver on a server can serve secure WebSocket. Most drivers never do: the Remote reaches a
driver it runs itself over the loopback interface. A driver that connects to its device with
ucr-ws-client may already use `rustls` there, with a crypto provider it chose.

## Decision

Secure WebSocket is an **optional Cargo feature, `tls`, off by default**, implemented with
**`rustls`** through `tokio-rustls`. The library depends on `rustls` **without a crypto
provider**: the driver installs the process default (`aws-lc-rs` or `ring`), and the library
reports an error if none is installed.

A certificate is given as PEM, or as a `rustls::ServerConfig` the driver built.

Alternatives considered:

- **`native-tls`.** Rejected: it links OpenSSL on Linux, which makes cross-compiling a driver
  for the Remote harder, and its server side wants PKCS#12 identities instead of the PEM files
  users have.
- **A provider chosen by the library.** Rejected: a driver that uses another one for its
  device connection would link two cryptography libraries.
- **TLS always compiled in.** Rejected: drivers on the Remote would carry code they cannot use.

## Consequences

**Positive**

- No TLS code or dependency in a driver that does not ask for it.
- One TLS stack and one crypto provider in a driver that also uses ucr-ws-client with `rustls`.
- Pure Rust up to the provider, so the library itself cross-compiles without a C toolchain.

**Negative / costs**

- A driver has one more line to write, the installation of the provider, and gets an error at
  start if it is missing.
- `rustls::ServerConfig` is accepted in the public API of the feature, so a new major version
  of `rustls` is a breaking change of that feature.
