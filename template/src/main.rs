//! {{driver_name}}: an integration driver for the Unfolded Circle Remote.

use tracing::info;
use ucr_integration::entity::{
    CommandError, EntityHandle, Switch, SwitchCommand, SwitchFeature, SwitchState,
};
use ucr_integration::{DriverMetadata, Error, Integration, ShutdownSignal};

#[tokio::main]
async fn main() -> Result<(), Error> {
    let _log = ucr_integration::logging::init();
    // Catches the stop signal of the Remote from here on, also while the driver starts.
    let signal = ShutdownSignal::new();

    // The metadata the Remote shows, from the same `driver.json` that goes into the archive.
    let metadata = DriverMetadata::from_json(include_str!("../driver.json"))?
        .with_version(env!("CARGO_PKG_VERSION"));
    let integration = Integration::builder(metadata).bind().await?;
    info!("listening on {}", integration.local_addr());

    // An entity that exists only in memory. Replace it with the entities of your device.
    integration
        .handle()
        .add_entity(
            Switch::entity("switch.demo", "Demo switch")
                .with_features([SwitchFeature::OnOff])
                .with_attributes(SwitchState::Off),
            |switch: EntityHandle<Switch>, command: SwitchCommand| async move {
                let state = match command {
                    SwitchCommand::On => SwitchState::On,
                    SwitchCommand::Off => SwitchState::Off,
                    _ => return Err(CommandError::NotImplemented("only on and off".into())),
                };
                switch.update(state).await.ok();
                Ok(())
            },
        )
        .await?;

    // Until the Remote stops the driver.
    integration.run_until(signal).await
}
