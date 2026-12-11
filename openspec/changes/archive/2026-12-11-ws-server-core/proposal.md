# Proposal

## Why

The library has no code yet. Everything else it will offer (entities, setup flows, voice
streaming) needs a WebSocket server that a Remote can connect to, authenticate with and exchange
Integration API messages with, and that stays up whatever a Remote sends. This change builds that
foundation and the Remote simulator the following changes are tested with.

## What Changes

- A Tokio WebSocket server (tokio-tungstenite) that accepts connections from any number of
  Remotes, keeps them alive with pings, bounds message sizes and outbound queues, and shuts down
  gracefully.
- Authentication: token in the `auth-token` header, token by `auth` message, or none.
- Message handling: the envelope (`req`, `resp`, `event`) is validated; malformed and unsupported
  messages get an error response and never end the connection by themselves.
- Driver information: `get_driver_version`, `get_driver_metadata` and `get_device_state` are
  answered from the driver metadata (`driver.json` or built in code) and the device state the
  driver sets; `device_state` events are broadcast when it changes.
- The library asks each Remote for its version, supported entity types and localization, for the
  later changes that depend on them.
- Message tracing on a dedicated `tracing` target, with secrets redacted.
- `ucr-integration-testing`: a Remote simulator that connects to a driver, authenticates, sends
  requests and events and collects what the driver sends.
- Public API added: `Integration`, `IntegrationBuilder`, `IntegrationHandle`, `DriverMetadata`,
  `Developer`, `Text`, `DeviceState`, `MessageTracing`, `Error`.

Not in this change: entities and subscriptions, setup flows, voice audio, the config store, mDNS,
environment variables, the logging initialisation, TLS. Requests for them are answered as
unsupported until their change lands.

## Capabilities

### New Capabilities

- `websocket-server`: accepting Remote connections, keep-alive, size and queue bounds, shutdown.
- `remote-authentication`: how a Remote proves it may use the driver, and what happens until it has.
- `message-handling`: validating Integration API messages and answering malformed, unknown and
  unsupported ones.
- `driver-information`: driver version, driver metadata and device state as a Remote sees them.
- `message-tracing`: logging the exchanged messages without leaking secrets.

### Modified Capabilities

None.

## Impact

- Integration API 0.20.0 messages: `auth_required`, `auth`, `authentication`, `get_driver_version`,
  `driver_version`, `get_driver_metadata`, `driver_metadata`, `get_device_state`, `device_state`,
  `connect`, `disconnect`, `enter_standby`, `exit_standby`, `result`, and as requests to the Remote
  `get_version`, `get_supported_entity_types`, `get_localization_cfg` (firmware 0.9.2 or newer; a
  Remote that does not answer them is served without that information).
- New dependencies of `ucr-integration`, all approved with the architecture plan:
  `tokio` (MIT), `tokio-tungstenite` (MIT), `tokio-util` (MIT), `futures-util` (MIT OR Apache-2.0),
  `uc_api` (Apache-2.0, git tag `v0.23.0`), `serde` and `serde_json` (MIT OR Apache-2.0),
  `tracing` (MIT), `thiserror` (MIT OR Apache-2.0). None sits behind a feature flag.
- New dependencies of `ucr-integration-testing`: `tokio`, `tokio-tungstenite`, `futures-util`,
  `serde_json`.
- `uc_api` is a git dependency, so the library cannot be published to crates.io until `uc_api` is.
