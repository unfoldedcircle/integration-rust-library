//! A driver with two entities that exist only in memory: a switch, and a button that turns the
//! switch off.
//!
//! Run it with `cargo run --example switch` and register it in the Remote as an external
//! integration with the URL `ws://<address of this computer>:9092`.

use tracing::info;
use ucr_integration::entity::{
    Button, ButtonCommand, CommandError, EntityHandle, Switch, SwitchCommand, SwitchFeature,
    SwitchState,
};
use ucr_integration::logging::Level;
use ucr_integration::setup::{Field, Form};
use ucr_integration::{DeviceState, DriverMetadata, Error, Integration, MessageTracing};

#[tokio::main]
async fn main() -> Result<(), Error> {
    // The debug level shows the traced messages.
    ucr_integration::logging::init_with_level(Level::Debug);

    let metadata = DriverMetadata::new(
        "switch-example",
        "Switch example",
        env!("CARGO_PKG_VERSION"),
    )?
    // Its own port, so that several examples can run and be configured at once.
    .with_port(9092)
    // The first page of the setup: the Remote keeps it until the version changes, so it
    // only says what the example does.
    .with_setup_form(Form::new("Switch example").field(Field::label(
        "info",
        "About this example",
        "Two entities that exist only in memory: a switch, and a button that turns the switch off.",
    )));
    let integration = Integration::builder(metadata)
        .message_tracing(MessageTracing::All)
        .bind()
        .await?;
    let handle = integration.handle();
    info!("listening on {}", integration.local_addr());

    // The handler of the switch. A real driver sends the command to its device here and
    // reports the state the device confirms.
    let lamp = handle
        .add_entity(
            Switch::entity("switch.lamp", "Lamp")
                .with_features([SwitchFeature::OnOff])
                .with_attributes(SwitchState::Off),
            |lamp: EntityHandle<Switch>, command: SwitchCommand| async move {
                let state = match command {
                    SwitchCommand::On => SwitchState::On,
                    SwitchCommand::Off => SwitchState::Off,
                    _ => return Err(CommandError::NotImplemented("only on and off".into())),
                };
                info!(?state, "the lamp was switched");
                lamp.update(state).await.ok();
                Ok(())
            },
        )
        .await?;

    // A handler can use the handles of other entities.
    handle
        .add_entity(
            Button::entity("button.all-off", "All off"),
            move |_button: EntityHandle<Button>, _command: ButtonCommand| {
                let lamp = lamp.clone();
                async move {
                    lamp.update(SwitchState::Off).await.ok();
                    Ok(())
                }
            },
        )
        .await?;

    handle.set_device_state(DeviceState::Connected).await?;

    // Until Ctrl-C or SIGTERM.
    integration.run_until_shutdown().await
}
