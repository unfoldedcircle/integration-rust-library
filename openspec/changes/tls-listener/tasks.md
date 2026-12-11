# Tasks

## 1. Feature and configuration

- [x] 1.1 `Cargo.toml`: feature `tls` with `tokio-rustls` and `rustls`; development dependencies for the tests
- [x] 1.2 `src/tls.rs`: `TlsConfig` with rustdoc and unit tests for unusable input; `Error::Tls`

## 2. Server

- [x] 2.1 `src/transport.rs`: several listeners, TLS handshake per connection, connection code generic over the stream
- [x] 2.2 `src/integration.rs`: `listen_tls`, `listen_tls_only`, `tls_local_addr`
- [x] 2.3 `src/mdns.rs`: `wss` and `wss_port` records with unit tests

## 3. Tests and documentation

- [x] 3.1 `tests/tls.rs`: both listeners, a plain client on the secure port, secure only
- [x] 3.2 `README.md` and `CHANGELOG.md`

## 4. Gates

- [x] 4.1 Run the verification lines of `openspec/config.yaml` and `openspec validate --changes --strict`; all pass

## Workflow follow-up

- Archive the change after its pull request has merged to `main`.
