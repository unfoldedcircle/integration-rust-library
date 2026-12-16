# Quick start

## Run an example

The examples are drivers that can be run. They simulate their devices in the process: no hardware is needed.

```shell
git clone https://github.com/unfoldedcircle/integration-rust-sdk
cd integration-rust-sdk
cargo run --example minimal
```

Register it in the Remote as an external integration with the URL `ws://<address of this computer>:9091`. Each example
has its own port, so several can run at once:

| Example | Port | Shows |
|---|---|---|
| [`minimal`](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/crates/ucr-integration/examples/minimal.rs) | 9091 | a driver without entities |
| [`switch`](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/crates/ucr-integration/examples/switch.rs) | 9092 | two entities that exist only in memory: a switch, and a button that turns the switch off |
| [`device`](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/crates/ucr-integration/examples/device.rs) | 9093 | a device with two entities, connected only while a Remote uses one of them |
| [`supervisor`](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/crates/ucr-integration/examples/supervisor.rs) | 9096 | a device that a supervisor keeps connected |
| [`long_command`](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/crates/ucr-integration/examples/long_command.rs) | 9097 | a remote entity whose commands take a while |
| [`media_browse`](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/crates/ucr-integration/examples/media_browse.rs) | 9098 | a media player whose library a Remote can browse and search |
| [`voice`](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/crates/ucr-integration/examples/voice.rs) | 9099 | a voice assistant that tells how much it heard |

The examples of a setup flow are listed in [The examples](setup/examples.md).

## A minimal driver

[`minimal`](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/crates/ucr-integration/examples/minimal.rs)
has no entities yet: a Remote can connect to it, read its metadata and see its device state.

The driver starts the log output. It logs at info level by default; `UC_LOG_LEVEL=debug` also shows the traced
messages:

```rust
ucr_integration::logging::init();
```

The metadata is what the Remote shows of the driver: its id, name and version, an icon and a description. The example
listens on a port of its own, and has an intro page for the setup. The Remote keeps that page until the version of the
driver changes, so it only says what the driver does. A driver that is installed on the Remote has the page in
`driver.json` as well, see [The intro page](setup/pages.md#the-intro-page):

```rust
let metadata = DriverMetadata::new("minimal", "Minimal example", env!("CARGO_PKG_VERSION"))?
    .with_icon("uc:integration")
    .with_description("A driver without entities.")
    .with_port(9091)
    .with_setup_form(
        Form::new("Minimal example").field(Field::label(
            "info",
            "About this example",
            "A driver without entities. A Remote can connect to it, read its metadata and see its device state.",
        )),
    );
```

The builder binds the WebSocket server. `MessageTracing::All` logs every message exchanged with a Remote, at debug
level:

```rust
let integration = Integration::builder(metadata)
    .message_tracing(MessageTracing::All)
    .bind()
    .await?;
info!("listening on {}", integration.local_addr());
```

The handle is how the driver talks to the library while it runs. A real driver sets the device state when it has
connected to its device. Then the driver serves Remotes until Ctrl-C or SIGTERM, which is how the Remote stops a
driver:

```rust
let handle = integration.handle();
handle.set_device_state(DeviceState::Connected).await?;

integration.run_until_shutdown().await
```

## An entity

An entity is added with the code that executes its commands. The driver reports what the device says with `update`,
whenever it says it. The library keeps the state and sends changes to the Remotes that use the entity:

```rust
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

lamp.update(SwitchState::Off).await?;
```

The example [`switch`](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/crates/ucr-integration/examples/switch.rs)
is a whole driver with entities.

## A driver of your own

Generate it from the [template](https://github.com/unfoldedcircle/integration-rust-sdk/tree/main/template) with
[cargo-generate](https://github.com/cargo-generate/cargo-generate):

```shell
cargo generate --git https://github.com/unfoldedcircle/integration-rust-sdk template
```

The new driver depends on the library from GitHub:

```toml
[dependencies]
ucr-integration = { git = "https://github.com/unfoldedcircle/integration-rust-sdk" }
```

`cargo run` starts it on your computer. Register it in the Remote as an external integration with the URL
`ws://<address of this computer>:9090`.

Its `package.sh` builds the archive that installs the driver on the Remote. Install the archive in the web configurator
of the Remote: in the integrations, choose _Add new_, then _Install custom_. The README of the generated driver has the
details.
