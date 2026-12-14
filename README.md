# Rust SDK for the UC Integration API

A library for writing integration drivers for the Unfolded Circle Remote Two and Remote 3 in Rust.

An integration driver is a WebSocket server that speaks the
[Integration API](https://github.com/unfoldedcircle/core-api/tree/main/integration-api): the Remote connects to the
driver, sets it up, subscribes to its entities and sends them commands. The library runs that server on
[Tokio](https://tokio.rs) and takes care of the protocol, so that a driver is mostly the code that talks to its devices.

⚠️ The library is under development and not ready for use yet. What exists so far:

- `ucr-integration`: the WebSocket server, authentication, driver metadata and device state; entities with typed
  commands and state updates (button, climate, cover, IR emitter, light, media player with media browsing and search,
  number, remote with checked button mappings and pages, select, sensor, switch, voice assistant and web view with
  checked options; other entity types in an untyped form); devices that group entities, with their connection state, a
  signal for when a Remote uses them and a supervisor that keeps them connected meanwhile; setup flows written as one
  asynchronous function, with typed pages, and a standard flow for drivers with a stored list of devices; voice
  assistants with the audio of the Remote's microphone as a sequence of chunks; message tracing; texts in every language
  from catalogs of translations, one JSON document per language with ICU MessageFormat values; settings from the
  environment variables of the Remote, a configuration store, mDNS advertisement, and log output with priorities for the
  systemd journal, or structured records in it with the optional feature `journald`. Secure WebSocket (`wss`) with the
  optional feature `tls`. Discovery of devices with mDNS, through the avahi daemon of the machine or in the process.
  With the feature `testing`, for the tests of a driver, `setup::SetupScript` answers the pages of a setup without a
  Remote.
- `ucr-integration-testing`: a simulated Remote for testing a driver without a device, with a session for running a
  setup, see its [README](crates/ucr-integration-testing/README.md).

## Example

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

See [crates/ucr-integration/examples](crates/ucr-integration/examples) for drivers that can be run.

To start a driver of your own, generate it from the [template](template) with
[cargo-generate](https://github.com/cargo-generate/cargo-generate):

```shell
cargo generate --git https://github.com/unfoldedcircle/integration-rust-library template
```

Its `package.sh` builds the archive that installs the driver on the Remote.

The [cookbook](https://unfoldedcircle.github.io/integration-rust-library/) shows how to write a driver, with the examples.

Porting a driver from the Python or Node.js library? Read [docs/book/porting.md](docs/book/porting.md) first.

Writing the setup of a driver? Read [docs/book/setup/index.md](docs/book/setup/index.md).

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
