# Proposal

## Why

A driver that runs on a server is reached over the network, and the token a Remote sends to
authenticate is readable on the way unless the connection is encrypted. The Integration API
provides for it: a driver may serve secure WebSocket (`wss`) and say so in its mDNS
advertisement. The library serves plain WebSocket only, so a driver cannot.

## What Changes

- A driver can serve secure WebSocket on a second listener next to the plain one, or on its own
  without a plain listener.
- The certificate and key are given as PEM, or as a ready `rustls::ServerConfig`.
- The mDNS advertisement names the secure listener: `wss_port` if the driver serves both, or
  `wss=true` if it serves secure WebSocket only.
- Public API added, all behind the new Cargo feature `tls` (not a default feature):
  `TlsConfig`, `IntegrationBuilder::listen_tls`, `IntegrationBuilder::listen_tls_only`,
  `Integration::tls_local_addr`, `Error::Tls`.

Not in this change: client certificates; an environment variable for the secure port (the
Remote does not set one); secure WebSocket in the Remote simulator.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `websocket-server`: a secure listener.
- `mdns-advertisement`: the TXT record names the secure listener.

## Impact

- Integration API 0.20.0: no message changes. `wss` and `wss_port` are TXT records of the
  driver advertisement (`doc/integration-driver/driver-advertisement.md`); a Remote of any API
  version that does not read them connects to the plain listener as before.
- New dependencies behind the feature `tls`: `tokio-rustls` 0.26 (MIT OR Apache-2.0) and
  `rustls` 0.23 (Apache-2.0 OR ISC OR MIT), both without a crypto provider: the driver installs
  the one it wants, as with ucr-ws-client, and both libraries share it. They bring
  `rustls-webpki` (ISC), `rustls-pki-types`, `zeroize` (MIT OR Apache-2.0) and `subtle`
  (BSD-3-Clause).
- New development dependencies, used by the tests only: `rcgen` 0.14 (MIT OR Apache-2.0) to
  issue a test certificate, and the `aws_lc_rs` provider of `rustls` (`aws-lc-rs`: ISC AND
  (Apache-2.0 OR ISC)). ucr-ws-client tests with the same two.
- Additive. Builds without the feature are unchanged.
