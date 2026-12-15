//! A driver with a device that has two entities. The device is simulated: "connecting" takes a
//! second, and the driver is only connected while a Remote uses one of the entities.
//!
//! Run it with `cargo run --example device` and register it in the Remote as an external
//! integration with the URL `ws://<address of this computer>:9093`.

use std::time::Duration;

use tracing::info;
use ucr_integration::entity::{CommandError, EntityHandle, Switch, SwitchCommand, SwitchState};
use ucr_integration::setup::{Field, Form};
use ucr_integration::{DeviceConnection, DeviceHandle, DriverMetadata, Error, Integration};

/// Turns a simulated outlet on or off.
async fn switch(outlet: EntityHandle<Switch>, command: SwitchCommand) -> Result<(), CommandError> {
    let state = match command {
        SwitchCommand::On => SwitchState::On,
        SwitchCommand::Off => SwitchState::Off,
        _ => return Err(CommandError::NotImplemented("only on and off".into())),
    };
    info!(outlet = outlet.id(), ?state, "switched");
    outlet.update(state).await.ok();
    Ok(())
}

/// Keeps the device connected while a Remote uses it.
async fn connection(strip: DeviceHandle) -> Result<(), Error> {
    let mut wanted = strip.wanted();
    loop {
        wanted.wait_for(true).await?;
        // Connecting keeps the states of the entities: a device that connects at once does
        // not make them unavailable for a moment.
        strip.set_connection(DeviceConnection::Connecting).await?;
        tokio::time::sleep(Duration::from_secs(1)).await;
        strip.set_connection(DeviceConnection::Connected).await?;
        info!("connected to the power strip");

        wanted.wait_for(false).await?;
        strip.set_connection(DeviceConnection::Disconnected).await?;
        info!("disconnected from the power strip: no Remote uses it");
    }
}

#[tokio::main]
async fn main() -> Result<(), Error> {
    // The level is info, or what the environment variable `UC_LOG_LEVEL` says.
    ucr_integration::logging::init();

    let metadata = DriverMetadata::new(
        "device-example",
        "Device example",
        env!("CARGO_PKG_VERSION"),
    )?
    // Its own port, so that several examples can run and be configured at once.
    .with_port(9093)
    // The first page of the setup: the Remote keeps it until the version changes, so it
    // only says what the example does.
    .with_setup_form(
        Form::new("Device example").field(Field::label(
            "info",
            "About this example",
            "A simulated device with two entities. Connecting takes a second, and the driver is only connected while a Remote uses one of the entities.",
        )),
    );
    let integration = Integration::builder(metadata).bind().await?;
    let handle = integration.handle();
    info!("listening on {}", integration.local_addr());

    let strip = handle.add_device("power-strip").await?;
    for (id, name) in [
        ("switch.outlet-1", "Outlet 1"),
        ("switch.outlet-2", "Outlet 2"),
    ] {
        let outlet = Switch::entity(id, name).with_attributes(SwitchState::Off);
        let handler = switch as fn(EntityHandle<Switch>, SwitchCommand) -> _;
        strip.add_entity(outlet, handler).await?;
    }
    tokio::spawn(connection(strip));

    // Until Ctrl-C or SIGTERM.
    integration.run_until_shutdown().await
}
