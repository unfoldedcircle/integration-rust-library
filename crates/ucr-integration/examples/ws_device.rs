//! A driver whose device is reached over WebSocket, with the `ucr-ws-client` crate. A
//! supervisor keeps the connection while a Remote uses the device.
//!
//! The device is any WebSocket echo server: the driver sends `on` or `off`, and takes the
//! text that comes back as the new state of the device. Start one, for example with
//! `websocat -s 8080`, then run the driver:
//!
//! ```sh
//! cargo run --example ws_device
//! # or with another device:
//! WS_URL=ws://192.168.1.30:8080 cargo run --example ws_device
//! ```
//!
//! Register it in the Remote as an external integration with the URL
//! `ws://<address of this computer>:9100`. Stop the echo server to see the entity turn
//! unavailable and the supervisor try again.

use std::sync::{Arc, Mutex};

use tracing::{info, warn};
use ucr_integration::entity::{CommandError, EntityHandle, Switch, SwitchCommand, SwitchState};
use ucr_integration::setup::{Field, Form};
use ucr_integration::supervisor::{ConnectError, Link, Supervisor};
use ucr_integration::{DriverMetadata, Integration};
use ucr_ws_client::{WebSocketConfig, WsClient, WsEvent};

/// The connection to the device while there is one. The command handler sends through it.
type Device = Arc<Mutex<Option<WsClient>>>;

/// Sends a command to the device. The state of the entity changes when the device answers.
async fn switch(
    _outlet: EntityHandle<Switch>,
    command: SwitchCommand,
    device: Device,
) -> Result<(), CommandError> {
    let text = match command {
        SwitchCommand::On => "on",
        SwitchCommand::Off => "off",
        _ => return Err(CommandError::NotImplemented("only on and off".into())),
    };
    let client = device.lock().unwrap().clone();
    let client = client
        .ok_or_else(|| CommandError::ServiceUnavailable("the device is not connected".into()))?;
    let sent = client.send_text(text).await;
    sent.map_err(|error| CommandError::Failed(error.to_string()))
}

/// One connection to the device, from connecting to its end.
async fn connection(
    link: Link,
    url: String,
    device: Device,
    outlet: EntityHandle<Switch>,
) -> Result<(), ConnectError> {
    let unreachable = |error: ucr_ws_client::Error| ConnectError::Unreachable(error.to_string());
    // The supervisor decides when to try again, so the client does not reconnect itself.
    let config = WebSocketConfig::builder()
        .max_reconnect_attempts(0_u32)
        .build();
    let config = config.map_err(|error| ConnectError::Unreachable(error.to_string()))?;
    let client = WsClient::builder("device", url.as_str(), config).map_err(unreachable)?;
    let (client, mut events) = client.spawn_events();
    client.connect().await.map_err(unreachable)?;
    info!("connected to the device at {url}");
    link.connected().await;
    *device.lock().unwrap() = Some(client.clone());

    let ended = loop {
        tokio::select! {
            // No Remote uses the device anymore.
            () = link.released() => break Ok(()),
            event = events.recv() => match event {
                // What the device reports is the state of the entity.
                Some(WsEvent::Text(text)) => {
                    let state = match text.trim() {
                        "on" => SwitchState::On,
                        "off" => SwitchState::Off,
                        other => {
                            warn!("the device sent something else: {other}");
                            continue;
                        }
                    };
                    outlet.update(state).await.ok();
                }
                Some(WsEvent::Disconnected | WsEvent::ReconnectExhausted) | None => {
                    break Err(ConnectError::Unreachable("the connection was lost".into()));
                }
                Some(_) => {}
            },
        }
    };
    device.lock().unwrap().take();
    client.stop().await;
    info!("disconnected from the device");
    ended
}

#[tokio::main]
async fn main() -> Result<(), ucr_integration::Error> {
    // The level is info, or what the environment variable `UC_LOG_LEVEL` says.
    ucr_integration::logging::init();
    let url = std::env::var("WS_URL").unwrap_or_else(|_| "ws://127.0.0.1:8080".to_owned());

    let metadata = DriverMetadata::new(
        "ws-device-example",
        "WebSocket device example",
        env!("CARGO_PKG_VERSION"),
    )?
    // Its own port, so that several examples can run and be configured at once.
    .with_port(9100)
    // The first page of the setup: the Remote keeps it until the version changes, so it
    // only says what the example does.
    .with_setup_form(
        Form::new("WebSocket device example").field(Field::label(
            "info",
            "About this example",
            "A device that is reached over WebSocket. The entity is unavailable while the device cannot be reached.",
        )),
    );
    let integration = Integration::builder(metadata).bind().await?;
    let handle = integration.handle();
    info!("listening on {}", integration.local_addr());

    let device = Device::default();
    let outlet = handle.add_device("outlet").await?;
    let for_commands = device.clone();
    let entity = Switch::entity("switch.outlet", "Outlet").with_attributes(SwitchState::Off);
    let entity = outlet
        .add_entity(entity, move |outlet, command| {
            switch(outlet, command, for_commands.clone())
        })
        .await?;

    Supervisor::new(&outlet)
        .run(move |link| connection(link, url.clone(), device.clone(), entity.clone()));

    // Until Ctrl-C or SIGTERM.
    integration.run_until_shutdown().await
}
