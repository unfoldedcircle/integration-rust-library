# ucr-integration: Rust SDK for the Unfolded Circle Integration API

[![CI](https://github.com/unfoldedcircle/integration-rust-library/actions/workflows/ci.yml/badge.svg)](https://github.com/unfoldedcircle/integration-rust-library/actions/workflows/ci.yml)
[![Cookbook](https://img.shields.io/badge/docs-cookbook-blue)](https://unfoldedcircle.github.io/integration-rust-library/)
[![MSRV](https://img.shields.io/badge/rustc-1.92+-orange)](Cargo.toml)
[![License](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-green)](#license)

**📖 Start with the cookbook: <https://unfoldedcircle.github.io/integration-rust-library/>**

Write integration drivers for the Unfolded Circle Remote Two and Remote 3 in Rust. The SDK runs the WebSocket server of
the [Integration API](https://github.com/unfoldedcircle/core-api/tree/main/integration-api) on
[Tokio](https://tokio.rs) and handles the protocol, the sessions, standby and the setup, so that your driver is mostly
the code that talks to your devices.

> [!WARNING]
> The library is under development and not ready for use yet.

## Why this SDK

- **Typed, hard to misuse.** Entities, commands, attributes and setup pages are Rust types. Invalid parameters are
  answered before your code runs, and invalid definitions fail when you add them.
- **The protocol is handled for you.** Authentication, heartbeat, subscriptions per Remote, standby and wake-up,
  version checks, and ordering of messages. Only changed attributes are sent, and only to the Remotes that use them.
- **Devices that connect when they are used.** Group entities by device, connect while a Remote uses it, and let the
  `Supervisor` retry with backoff when the device can't be reached.
- **Setup flows as plain async code.** Each page is an `await`. Or use the standard flow for a list of devices, with
  discovery, pairing, settings pages, backup and restore, all translated into 15 languages.
- **Concurrent and robust.** A slow command doesn't block other devices, handler panics are caught, and timeouts are
  enforced. Built on Tokio tasks and channels: one engine task owns the state of the driver.
- **Testable without a Remote.** `RemoteSimulator` plays the Remote in your tests, and `SetupScript` answers the pages
  of a setup in a unit test.
- **Ready for the Remote.** A driver template with a packaging script and CI, logs with systemd journal priorities,
  configuration stores, mDNS advertisement and device discovery.

## Quick start

Generate a driver from the [template](template) with [cargo-generate](https://github.com/cargo-generate/cargo-generate):

```shell
cargo generate --git https://github.com/unfoldedcircle/integration-rust-library template
```

Or add the SDK to an existing project:

```toml
[dependencies]
ucr-integration = { git = "https://github.com/unfoldedcircle/integration-rust-library" }
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
```

A whole driver with one switch:

```rust
use ucr_integration::entity::{CommandError, EntityHandle, Switch, SwitchCommand, SwitchState};
use ucr_integration::{DeviceState, DriverMetadata, Error, Integration};

#[tokio::main]
async fn main() -> Result<(), Error> {
    ucr_integration::logging::init();
    let metadata = DriverMetadata::from_json(include_str!("../driver.json"))?;
    let integration = Integration::builder(metadata).bind().await?;
    let handle = integration.handle();

    // An entity and the code that executes its commands.
    let lamp = handle
        .add_entity(
            Switch::entity("switch.lamp", "Lamp"),
            |lamp: EntityHandle<Switch>, command: SwitchCommand| async move {
                let state = match command {
                    SwitchCommand::On => SwitchState::On,
                    SwitchCommand::Off => SwitchState::Off,
                    _ => return Err(CommandError::NotImplemented("only on and off".into())),
                };
                // Send the command to the device here.
                lamp.update(state).await.ok();
                Ok(())
            },
        )
        .await?;

    // Report what the device says, whenever it says it. The library keeps the state and sends
    // changes to the Remotes that use the entity.
    lamp.update(SwitchState::Off).await?;
    handle.set_device_state(DeviceState::Connected).await?;

    // Until Ctrl-C or SIGTERM.
    integration.run_until_shutdown().await
}
```

Run the [examples](crates/ucr-integration/examples) against a Remote on your network, for example
`cargo run --example switch`. The [quick start](https://unfoldedcircle.github.io/integration-rust-library/quick-start.html)
explains them.

## What's included

| Area | What the SDK offers |
| --- | --- |
| Entities | button, climate, cover, IR emitter, light, media player, number, remote, select, sensor, switch, voice assistant, web view; any other type untyped |
| Media | media browsing and search with paging, and the play position by the rules of the Integration API |
| Devices | grouping of entities, connection states, a signal while a Remote uses the device, and the `Supervisor` |
| Setup | setup flows as async functions with typed pages; a standard flow for a stored list of devices |
| Voice | voice assistant sessions with the audio of the Remote's microphone as a stream of chunks |
| Runtime | environment settings of the Remote, configuration and device stores, mDNS advertisement and discovery |
| Texts | translations from JSON catalogs with ICU MessageFormat, one document per language |
| Logging | log output for a terminal and the systemd journal, the level at runtime, and message tracing with redaction |
| Testing | `RemoteSimulator` in the crate [`ucr-integration-testing`](crates/ucr-integration-testing/README.md), and `SetupScript` |

### Feature flags

| Feature | Default | What it adds |
| --- | --- | --- |
| `logging` | yes | `logging::init`: log output for a terminal and for the systemd journal |
| `mdns` | yes | mDNS advertisement of the driver |
| `journald` | no | structured records written to the systemd journal directly |
| `tls` | no | secure WebSocket (`wss`) with rustls |
| `testing` | no | `setup::SetupScript` for the tests of a driver; enable it in the dev-dependencies only |

## Documentation

- **[Cookbook](https://unfoldedcircle.github.io/integration-rust-library/):** entities, devices, media players, voice
  assistants, the setup flow, testing, logging, and packaging a driver for the Remote.
- **[Porting from Python or Node.js](https://unfoldedcircle.github.io/integration-rust-library/porting.html):** what
  a driver did there, and what to do instead.
- **API documentation:** `cargo doc --open -p ucr-integration`.
- **[Examples](crates/ucr-integration/examples):** drivers you can run, from a single switch to a hub with a setup.

## Requirements

- Rust 1.92 or newer, edition 2024.
- A Tokio runtime.
- For the Remote: [cross](https://github.com/cross-rs/cross) and Docker to build the static `aarch64` binary; the
  template's `package.sh` does the rest.

## Development

Non-trivial work is planned as an [OpenSpec](https://openspec.dev) change before it is implemented, and architecture
decisions are recorded as ADRs. See [docs/workflow.md](docs/workflow.md) and [docs/adr](docs/adr/README.md).

## Contributing

Please read [CONTRIBUTING.md](CONTRIBUTING.md) for details on how to contribute and submit pull requests to us.

## Versioning

We use [SemVer](http://semver.org/) for versioning. For the versions available, see the
[tags on this repository](https://github.com/unfoldedcircle/integration-rust-library/tags).

The major changes found in each new release are listed in the [changelog](./CHANGELOG.md).

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or
[MIT license](LICENSE-MIT) at your option.
