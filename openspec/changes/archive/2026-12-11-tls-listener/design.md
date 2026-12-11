# Design

## Context

Current State Analysis, measured at commit `9b2ecb9` (`docs/archive-openspec-changes`):

- `transport::serve` (`src/transport.rs:51`) accepts on one `TcpListener` and spawns
  `connection` (`src/transport.rs:94`) per socket. `connection`, `handshake`
  (`src/transport.rs:225`) and `write` (`src/transport.rs:264`) are written for `TcpStream`.
- `Integration` holds one listener and one address (`src/integration.rs:52`);
  `IntegrationBuilder::bind_in` binds it (`src/integration.rs:354`).
- `mdns::publish` gets one port and `txt_record` writes five records (`src/mdns.rs:22`).
- No TLS code and no TLS dependency. 344 tests.

The Home Assistant driver, which this library is to replace the server part of, serves plain
WebSocket on one port and optionally secure WebSocket on a second one.

## Goals / Non-Goals

**Goals:** secure WebSocket as an optional Cargo feature; the same connection handling for
both listeners; nothing changes for a build without the feature.

**Non-Goals:** client certificates; reloading a certificate while the driver runs (a driver
that needs it gives its own `rustls::ServerConfig` with a certificate resolver); plain and
secure WebSocket on one port; secure WebSocket in the Remote simulator.

## Decisions

### Public API (feature `tls`, additive)

```rust
pub struct TlsConfig { .. }          // Clone; Debug prints no key material
impl TlsConfig {
    pub fn from_pem(certificates: impl AsRef<[u8]>, key: impl AsRef<[u8]>) -> Result<Self, Error>;
    pub fn from_pem_files(certificates: impl AsRef<Path>, key: impl AsRef<Path>) -> Result<Self, Error>;
}
impl From<rustls::ServerConfig> for TlsConfig
impl From<Arc<rustls::ServerConfig>> for TlsConfig

impl IntegrationBuilder {
    pub fn listen_tls(self, addr: impl Into<SocketAddr>, tls: impl Into<TlsConfig>) -> Self;
    pub fn listen_tls_only(self, addr: impl Into<SocketAddr>, tls: impl Into<TlsConfig>) -> Self;
}
impl Integration {
    pub fn tls_local_addr(&self) -> Option<SocketAddr>;
}
pub enum Error { .., Tls(String) }
```

```rust
rustls::crypto::aws_lc_rs::default_provider().install_default().ok();
let tls = TlsConfig::from_pem_files("cert.pem", "key.pem")?;
let integration = Integration::builder(metadata)
    .listen_tls(([0, 0, 0, 0], 9443), tls)
    .bind()
    .await?;
```

- **Two methods instead of a switch for the plain listener.** `listen_tls` adds the secure
  listener, `listen_tls_only` adds it and drops the plain one. A separate
  `plain_listener(false)` would allow a driver without any listener, which would need an error
  of its own.
- **The secure address is given in code.** The Remote sets no environment variable for it, and
  a driver that the Remote runs is reached over the loopback interface without TLS.
- **`Integration::local_addr` stays infallible:** it is the address of the plain listener, or
  of the secure one if there is no plain listener, which is also the port that is advertised.
- **PEM as the first-class input.** It is what a user has; `from_pem` takes the chain and the
  key (PKCS#8, PKCS#1 or SEC1). The `From` implementations are for a driver that builds its own
  configuration; they make `rustls` 0.23 part of the public API of the feature.
- **The driver installs the crypto provider**, as with ucr-ws-client, so both libraries use the
  same one and the library does not pull one in. `from_pem` uses the process default and
  returns `Error::Tls` if none is installed; it never panics.

### Transport

`serve` takes the listeners (one or two), each with its security, and runs the existing accept
loop for each; the connection ids come from one counter. A connection of the secure listener
does the TLS handshake in its own task under the 10-second `HANDSHAKE_TIMEOUT` and then runs
the same code as a plain one, which becomes generic over the stream type. The WebSocket
handshake keeps its own 10 seconds. Shutdown is unchanged: each accept loop closes its
connections within the same grace period.

No new queue or buffer. New bound: 10 seconds for the TLS handshake.

### mDNS

`publish` gets the ports of both listeners. Both: the plain port is the service port and
`wss_port` is added. Secure only: the secure port is the service port and `wss=true` is added.

## Risks / Trade-offs

Failure Mode Analysis:

- [A client connects to the secure port and sends nothing] → the TLS handshake times out after
  10 seconds in the connection's own task; the accept loop is never blocked by a handshake.
- [A plain client on the secure port, or a client that rejects the certificate] → the handshake
  fails, the connection is dropped and logged at info level, nothing else is affected.
- [No crypto provider installed] → `TlsConfig::from_pem` returns `Error::Tls`. A configuration
  the driver built itself already contains its provider.
- [One of the two addresses cannot be bound] → `bind` returns `Error::Bind` with that address;
  the listener that was bound is dropped.
- [A self-signed certificate] → the Remote has to trust it; that is outside the library and is
  said in the documentation of `listen_tls`.
- [`rustls` in the public API] → a new major version of `rustls` is a breaking change of the
  feature. Accepted: ucr-ws-client exposes it in the same way, and the PEM constructors do not
  depend on it.

## Migration Plan

Nothing to migrate. Verification target: unit tests for the TLS configuration errors and the
TXT records; end-to-end tests with a certificate issued in the test: a secure and a plain
connection to one driver, a plain client on the secure port, secure only. Feature `tls`, run
by the `--all-features` legs of CI.

## Open Questions

None.
