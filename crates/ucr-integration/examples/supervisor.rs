//! A driver whose device is kept connected by a supervisor. The device is simulated: it
//! cannot be reached at first, and reports a new temperature every few seconds once it is
//! connected.
//!
//! Run it with `cargo run --example supervisor` and register it in the Remote as an external
//! integration with the URL `ws://<address of this computer>:9096`.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use tracing::info;
use ucr_integration::entity::{EntityHandle, NoCommands, Sensor, SensorDeviceClass, SensorUpdate};
use ucr_integration::setup::{Field, Form};
use ucr_integration::supervisor::{ConnectError, Link, Supervisor};
use ucr_integration::{DriverMetadata, Error, Integration};

/// One connection to the simulated thermometer: from connecting to its end.
async fn connection(
    link: Link,
    attempts: Arc<AtomicU32>,
    temperature: EntityHandle<Sensor>,
) -> Result<(), ConnectError> {
    // "Connecting" takes a moment, and the first two attempts fail.
    tokio::time::sleep(Duration::from_millis(300)).await;
    if attempts.fetch_add(1, Ordering::Relaxed) < 2 {
        return Err(ConnectError::Unreachable("no answer".into()));
    }
    link.connected().await;
    info!("connected to the thermometer");

    let mut value = 21.0;
    let mut readings = tokio::time::interval(Duration::from_secs(5));
    loop {
        tokio::select! {
            // No Remote uses the thermometer anymore.
            () = link.released() => {
                info!("disconnected from the thermometer: no Remote uses it");
                return Ok(());
            }
            // A Remote woke up: give it a fresh value at once.
            () = link.woken() => readings.reset_immediately(),
            _ = readings.tick() => {
                value += 0.1;
                temperature.update(SensorUpdate::new().value(value)).await.ok();
            }
        }
    }
}

#[tokio::main]
async fn main() -> Result<(), Error> {
    // The level is info, or what the environment variable `UC_LOG_LEVEL` says.
    ucr_integration::logging::init();

    let metadata = DriverMetadata::new(
        "supervisor-example",
        "Supervisor example",
        env!("CARGO_PKG_VERSION"),
    )?
    // Its own port, so that several examples can run and be configured at once.
    .with_port(9096)
    // The first page of the setup: the Remote keeps it until the version changes, so it
    // only says what the example does.
    .with_setup_form(
        Form::new("Supervisor example").field(Field::label(
            "info",
            "About this example",
            "A simulated device that a supervisor keeps connected. It cannot be reached at first, and reports a new temperature every few seconds once it is connected.",
        )),
    );
    let integration = Integration::builder(metadata).bind().await?;
    let handle = integration.handle();
    info!("listening on {}", integration.local_addr());

    let thermometer = handle.add_device("thermometer").await?;
    let sensor = Sensor::entity("sensor.temperature", "Temperature")
        .with_device_class(SensorDeviceClass::Temperature);
    let temperature = thermometer.add_entity(sensor, NoCommands).await?;

    // Connected while a Remote uses the thermometer, tried again while it cannot be reached.
    let attempts = Arc::new(AtomicU32::new(0));
    Supervisor::new(&thermometer)
        .run(move |link| connection(link, attempts.clone(), temperature.clone()));

    // Until Ctrl-C or SIGTERM.
    integration.run_until_shutdown().await
}
