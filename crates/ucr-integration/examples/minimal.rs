//! A minimal driver. It has no entities yet: a Remote can connect to it, read its metadata and
//! see its device state.
//!
//! Run it with `cargo run --example minimal` and register it in the Remote as an external
//! integration with the URL `ws://<address of this computer>:9090`.

use tracing::{Level, info};
use ucr_integration::{DeviceState, DriverMetadata, Error, Integration, MessageTracing};

#[tokio::main]
async fn main() -> Result<(), Error> {
    // Debug level shows the traced messages.
    tracing_subscriber::fmt()
        .with_max_level(Level::DEBUG)
        .init();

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

    integration
        .run_until(async {
            tokio::signal::ctrl_c().await.ok();
            info!("shutting down");
        })
        .await
}
