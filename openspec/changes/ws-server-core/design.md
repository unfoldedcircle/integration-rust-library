# Design

## Context

Current State Analysis, measured at commit `99dae81` (`feat/bootstrap-repo`):

- `crates/ucr-integration/src/lib.rs:1-6` and `crates/ucr-integration-testing/src/lib.rs:1-5` hold
  a crate doc comment each and no code. Neither crate has a dependency
  (`crates/ucr-integration/Cargo.toml:1-15`).
- Workspace lints forbid `unsafe_code` and deny `missing_docs` (`Cargo.toml:13-16`).
- No ADR other than 0001; `openspec/specs/` is empty.

Constraints from outside the repository:

- The wire model is `uc_api` v0.23.0. Its `WsMessage` has every field optional
  (`src/ws/mod.rs`), message names are the strum enums `R2Request`, `R2Event`, `R2Response`,
  `DriverRequest`, `DriverResponse`, `DriverEvent` (`src/intg/ws/mod.rs`), and it has no type for
  the driver metadata of the Integration API (`IntegrationDriver` is the Core model with required
  `driver_type`, `driver_url`, `enabled`).
- Existing wrappers accept a WebSocket connection on any path and always send `authentication`
  with code 200 after connecting, also after header authentication; Remotes in the field are
  used to that.

## Goals / Non-Goals

**Goals:**

- A server that no Remote input and no later driver callback can take down or stall.
- State owned by one task, testable without sockets.
- The Remote simulator the following changes build their end-to-end tests on.

**Non-Goals:**

- Entities, subscriptions, setup, voice, config store, mDNS, environment variables, logging
  initialisation, TLS (later changes).
- A public API for requests to the Remote. The answers are stored per session for later changes.

## Decisions

### Public API

```rust
// crates/ucr-integration
pub struct Integration { /* bound listener, engine */ }
impl Integration {
    pub fn builder(metadata: DriverMetadata) -> IntegrationBuilder;
    pub fn handle(&self) -> IntegrationHandle;
    pub fn local_addr(&self) -> SocketAddr;
    pub async fn run(self) -> Result<(), Error>;
    pub async fn run_until(self, shutdown: impl Future<Output = ()> + Send) -> Result<(), Error>;
}
impl IntegrationBuilder {
    pub fn listen(self, addr: impl Into<SocketAddr>) -> Self;
    pub fn auth_token(self, token: impl Into<String>) -> Self;
    pub fn heartbeat(self, interval: Duration, timeout: Duration) -> Self;
    pub fn max_message_size(self, bytes: usize) -> Self;
    pub fn message_tracing(self, tracing: MessageTracing) -> Self;
    pub async fn bind(self) -> Result<Integration, Error>;
}
#[derive(Clone)] pub struct IntegrationHandle { /* sender to the engine */ }
impl IntegrationHandle {
    pub async fn set_device_state(&self, state: DeviceState) -> Result<(), Error>;
}
#[non_exhaustive] pub enum DeviceState { Connected, Connecting, Disconnected, Error }
#[non_exhaustive] pub enum MessageTracing { Off, Incoming, Outgoing, All }
pub struct DriverMetadata { /* private */ }
impl DriverMetadata {
    pub fn new(driver_id: impl Into<String>, name: impl Into<Text>, version: impl Into<String>) -> Result<Self, Error>;
    pub fn from_json(json: &str) -> Result<Self, Error>;
    // setters (`with_…`): version, icon, description, developer, home_page, min_core_api, release_date, port
    // getters: driver_id, name, version, port
}
pub struct Text { /* language code -> text */ }   // From<&str> and From<String> are English
#[non_exhaustive] pub enum Error { Bind { addr, source }, InvalidMetadata(String), Stopped }
```

```rust
let metadata = DriverMetadata::from_json(include_str!("../driver.json"))?;
let integration = Integration::builder(metadata).bind().await?;
let handle = integration.handle();
tokio::spawn(async move { handle.set_device_state(DeviceState::Connected).await });
integration.run_until(async { tokio::signal::ctrl_c().await.ok(); }).await?;
```

Nothing is breaking: there was no API. `bind` is separate from `run` so that the bound address is
known (port 0 in tests) and the handle works before `run` is polled.

`run_until` takes a future instead of a `CancellationToken`, so `tokio-util` does not become part
of the public API. Alternative considered: a `shutdown()` method on the handle; rejected because
the caller that owns `run` is the one that knows when to stop, as in `axum::serve`.

### One engine task owns all state; connections are tasks that talk to it

```
listener task ──accept──▶ connection task (one per Remote, owns the socket)
                              │  Input (bounded mpsc 256, awaited: back-pressure on the Remote)
                              ▼
IntegrationHandle ──Input──▶ engine task: Core (pure) ──Effect──▶ per-connection outbound queue
```

- `engine::Core` is a plain struct: `fn handle(&mut self, input: Input) -> Vec<Effect>`. It knows
  no sockets and no clock, and is unit-tested by feeding inputs and comparing effects.
  `Input`: `Connected`, `Message`, `Invalid`, `Disconnected`, `AuthTimeout`, `SetDeviceState`.
  `Effect`: `Send`, `Close`, `StartAuthTimer`.
- The engine task applies effects. `Send` uses `try_send` on the connection's outbound queue; if
  the queue is full or closed the engine cancels that connection. The engine never awaits a
  Remote.
- A connection task is one `select!` loop over the socket, its outbound queue, the heartbeat
  timer, its own cancel token and the shutdown token. It parses text frames into `Incoming` and
  awaits the engine's input queue.

Alternatives considered: Actix actors as in the existing drivers (ruled out by the requirements;
ADR 0002); shared state behind `Arc<Mutex<…>>` with per-connection handlers (rejected: lock
ordering across sessions, entities and setup becomes the hard part, and it cannot be tested
without sockets); separate reader and writer tasks per connection as sketched in the
architecture plan (rejected for now: one task with a write timeout gives the same bounds with no
coordination between two tasks; it can be split later without changing behaviour).

### Wire types come from `uc_api`; the public API is the library's own

Text frames are deserialized into `uc_api::ws::WsMessage` and validated into
`protocol::Incoming::{Request, Response, Event}`. Outgoing messages are built with the
`WsMessage` constructors and the `uc_api::intg::ws` name enums. Public types (`DeviceState`,
`DriverMetadata`, `Text`) are defined here and converted, so a `uc_api` release does not change
the library's API (ADR 0003). `DriverMetadata` is a local serde type because `uc_api` has none;
unknown `driver.json` keys are kept in a flattened map and `port` is not serialized.

### Authentication

No token: `authentication` 200 with `req_id` 0 right after the upgrade. Token and `auth-token`
header: compared in the handshake callback, HTTP 401 on mismatch, otherwise as without a token.
Token and no header: `auth_required`, then the `auth` request decides. One code path serves both
methods, so the driver needs no setting for which one the Remote uses. Tokens are compared in
constant time.

### Logging

`tracing` with a `conn` span per connection that carries the connection id and peer address
(ADR 0004). Message tracing is a separate target, `ucr_integration::msg`, at debug level; the
redaction works on the parsed JSON value and is applied only when a message is traced.

### Remote simulator

```rust
// crates/ucr-integration-testing
let mut remote = RemoteSimulator::connect(addr).await?;                     // or ::builder(addr).header_token("t").connect()
let resp = remote.request("get_driver_version", None).await?;               // serde_json::Value
remote.send_event("enter_standby", None).await?;
let event = remote.expect_event("device_state").await?;
remote.expect_silence(Duration::from_millis(100)).await?;
assert_eq!(remote.expect_close().await?, Some(1001));
```

It is a plain WebSocket client working on `serde_json::Value`, deliberately without `uc_api`, so
the tests do not share the code under test. By default it answers `get_version`,
`get_supported_entity_types` and `get_localization_cfg` and consumes the `authentication`
message; both can be switched off (`manual_answers`, `manual_authentication`). Every wait has a
timeout (default 2 seconds).

### Bounds

| Bound | Default | When exceeded |
|---|---|---|
| Engine input queue | 256 | connection tasks and handles wait (back-pressure) |
| Outbound queue per connection | 256 messages | that connection is closed |
| Write timeout per message | 10 s | that connection is closed |
| Incoming message size | 256 KiB (configurable) | that connection is closed by the WebSocket layer |
| Handshake timeout | 10 s | the TCP connection is dropped |
| Authentication timeout | 10 s | that connection is closed with 1008 |
| Malformed messages in a row | 10 | that connection is closed with 1008 |
| Heartbeat | ping 20 s, timeout 40 s (configurable) | that connection is closed |
| Close handshake | 2 s for the Remote to answer a close frame | the connection is dropped |
| Shutdown grace period | 5 s | remaining connection tasks are aborted |

## Risks / Trade-offs

Failure Mode Analysis (transport, authentication, dispatch, task lifecycle):

- [A Remote opens connections and never finishes the handshake] → handshake timeout of 10 s per
  connection; each costs one task and no engine state.
- [A Remote stops reading] → bounded outbound queue and write timeout close only that connection.
- [The engine task panics] → the engine holds no driver callbacks in this change; `run` returns
  `Error::Stopped` when the engine ends unexpectedly, and connection tasks end when its input
  queue closes.
- [A handle is used after the integration stopped] → `Error::Stopped`, no panic.
- [Token comparison leaks timing] → constant-time comparison of equal-length inputs; the length
  is not secret.
- [A token is logged] → the `auth-token` header is never logged, message contents are logged
  only by message tracing, which redacts.
- [The close frame is lost because the socket is dropped right after it] → after sending a
  close frame the connection task waits up to 2 s for the Remote's answer before it drops the
  socket.
- [Shutdown while a connection task is blocked on a write] → write timeout, then the grace
  period aborts the task.
- [Messages of one Remote are answered out of order] → one connection task feeds one engine
  queue; the engine answers in arrival order.
- [`uc_api` cannot parse a message of a newer Remote] → the envelope has only optional fields
  and unknown keys are collected, so parsing fails only for invalid JSON; names are matched as
  strings and unknown ones are answered with 501 or ignored.

Trade-offs:

- Accepting any request path differs from the architecture plan (`/ws` only). The existing
  wrappers accept any path and registered drivers use URLs without `/ws`.
- `authentication` 200 is also sent after header authentication, which the specification does not
  require; existing wrappers do it and it carries the driver version.

## Migration Plan

Nothing to migrate. Verification target: unit tests for `protocol`, `engine::Core`, metadata and
redaction; end-to-end tests in `crates/ucr-integration/tests/` that start a real server on
`127.0.0.1:0` and drive it with `RemoteSimulator`. Built with default features (the crates have no
feature flags yet). No test needs a Remote or the core simulator.

## Open Questions

- Should `api-model-rs` get the Integration API `DriverMetadata` type? If so the local type is
  replaced without a public API change.
