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
- `ucr-integration-testing`: `RemoteSimulator`, a simulated Remote for testing a driver without a device.

---
