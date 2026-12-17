//! A remote entity whose commands take a while. The handler starts the sending in a task of
//! its own and returns at once, so the Remote gets its answer in time and the next command is
//! not held up. The next command stops what is still being sent, between two sends: stopping
//! the task in the middle of a send could leave the device with half a command.
//!
//! The entity has press-and-hold: a held button arrives as a `Hold`, which sends the command
//! until its `Release`, and a `stop_send` with nothing held as a `Stop`, which ends the
//! repetitions of a `Send`.
//!
//! Run it with `cargo run --example long_command` and register it in the Remote as an external
//! integration with the URL `ws://<address of this computer>:9097`.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio_util::sync::CancellationToken;
use tracing::info;
use ucr_integration::entity::{CommandError, EntityHandle, Remote, RemoteCommand, RemoteState};
use ucr_integration::setup::{Field, Form};
use ucr_integration::{DeviceState, DriverMetadata, Error, Integration};

/// The pause between repetitions when the Remote does not say.
const DEFAULT_DELAY: Duration = Duration::from_millis(200);

/// Sends one command to the device. A real driver talks to its device here.
async fn send(command: &str) {
    info!(command, "sent");
    tokio::time::sleep(Duration::from_millis(50)).await;
}

#[tokio::main]
async fn main() -> Result<(), Error> {
    ucr_integration::logging::init();

    let metadata = DriverMetadata::new(
        "long-command-example",
        "Long command example",
        env!("CARGO_PKG_VERSION"),
    )?
    // Its own port, so that several examples can run and be configured at once.
    .with_port(9097)
    // The intro page of the setup: the Remote keeps it until the version changes, so it
    // only says what the example does.
    .with_setup_form(
        Form::new("Long command example").field(Field::label(
            "info",
            "About this example",
            "A remote entity whose commands take a while. The next command stops what is still being sent.",
        )),
    );
    let integration = Integration::builder(metadata).bind().await?;
    let handle = integration.handle();

    // Stops the sending in progress, if any.
    let sending: Arc<Mutex<Option<CancellationToken>>> = Arc::default();
    handle
        .add_entity(
            Remote::entity("remote.tv", "TV")
                .with_simple_commands(["VOLUME_UP", "VOLUME_DOWN", "CHANNEL_UP"])
                .with_press_and_hold()
                .with_attributes(RemoteState::On),
            move |_tv: EntityHandle<Remote>, command: RemoteCommand| {
                let sending = sending.clone();
                async move {
                    // A new command stops the one that is still being sent. Commands of a
                    // device run one at a time, so no other command is between these lines.
                    if let Some(previous) = sending.lock().unwrap().take() {
                        previous.cancel();
                    }
                    let (commands, repeat, delay) = match command {
                        RemoteCommand::Send {
                            command,
                            repeat,
                            delay,
                            ..
                        } => (vec![command], repeat, delay),
                        RemoteCommand::SendSequence {
                            sequence,
                            repeat,
                            delay,
                            ..
                        } => (sequence, repeat, delay),
                        // Held: sent until the release.
                        RemoteCommand::Hold { command, .. } => (vec![command], u32::MAX, None),
                        // Stopped above already.
                        RemoteCommand::Release { .. } | RemoteCommand::Stop { .. } => {
                            return Ok(());
                        }
                        _ => return Err(CommandError::NotImplemented("only sending".into())),
                    };
                    let delay = delay.unwrap_or(DEFAULT_DELAY);
                    let stop = CancellationToken::new();
                    *sending.lock().unwrap() = Some(stop.clone());
                    // A sequence is repeated as a whole: `[A, B]` twice is `A B A B`.
                    tokio::spawn(async move {
                        for _ in 0..repeat.max(1) {
                            for command in &commands {
                                // A send runs to its end; the stop is taken before the next.
                                if stop.is_cancelled() {
                                    return;
                                }
                                send(command).await;
                                tokio::select! {
                                    () = stop.cancelled() => return,
                                    () = tokio::time::sleep(delay) => {}
                                }
                            }
                        }
                    });
                    Ok(())
                }
            },
        )
        .await?;

    handle.set_device_state(DeviceState::Connected).await?;

    // Until Ctrl-C or SIGTERM.
    integration.run_until_shutdown().await
}
