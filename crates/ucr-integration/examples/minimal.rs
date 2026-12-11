//! A minimal driver. It has no entities yet: a Remote can connect to it, read its metadata and
//! see its device state.
//!
//! Run it with `cargo run --example minimal` and register it in the Remote as an external
//! integration with the URL `ws://<address of this computer>:9090`.

use tracing::info;
use ucr_integration::logging::Level;
use ucr_integration::{DeviceState, DriverMetadata, Error, Integration, MessageTracing};

#[tokio::main]
async fn main() -> Result<(), Error> {
    // The debug level shows the traced messages.
    ucr_integration::logging::init_with_level(Level::Debug);

    let metadata = DriverMetadata::new("minimal", "Minimal example", env!("CARGO_PKG_VERSION"))?
        .with_icon("uc:integration")
        .with_description("A driver without entities.");
    let integration = Integration::builder(metadata)
        .message_tracing(MessageTracing::All)
        .bind()
        .await?;
    info!("listening on {}", integration.local_addr());

    // A real driver sets the state when it has connected to its device.
    let handle = integration.handle();
    handle.set_device_state(DeviceState::Connected).await?;

    // Until Ctrl-C or SIGTERM.
    integration.run_until_shutdown().await
}
