# integration-rust-library Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## Unreleased

_Changes in the next release_

### Added

- `ucr-integration`: the WebSocket server of a driver (`Integration`, `IntegrationBuilder`, `IntegrationHandle`).
  It serves several Remotes, detects idle connections, bounds message sizes and queues, and shuts down gracefully.
- Authentication of Remotes with a token, in the `auth-token` header or with an `auth` message.
- Driver metadata from `driver.json` or built in code (`DriverMetadata`, `Developer`, `Text`), answered to
  `get_driver_metadata` and `get_driver_version`.
- The device state of the driver (`DeviceState`), sent to the Remotes when it changes and on request.
- Message tracing on the log target `ucr_integration::msg` with secrets redacted (`MessageTracing`).
- Entities (`ucr_integration::entity`): a driver adds, redefines and removes entities at any time with
  `IntegrationHandle::add_entity` and `EntityHandle`. The library keeps their attributes, sends only changes to the
  Remotes that subscribed, and sends a Remote what it missed during standby.
- Entity commands arrive typed at a `CommandHandler`, in order per entity, with a deadline
  (`IntegrationBuilder::command_timeout`); errors and panics of a handler become error responses (`CommandError`).
- Entity kinds `Switch` and `Button`, and `Raw` for every other entity type.
- `ucr-integration-testing`: `RemoteSimulator`, a simulated Remote for testing a driver without a device.

---
