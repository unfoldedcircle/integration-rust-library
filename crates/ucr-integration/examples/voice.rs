//! A driver with a voice assistant that understands nothing, but tells how much it heard.
//!
//! Run it with `cargo run --example voice`, register it in the Remote as an external
//! integration with the URL `ws://<address of this computer>:9099`, add the entity to a page
//! and hold the voice button of the Remote.

use tracing::info;
use ucr_integration::entity::{VoiceAssistant, VoiceAssistantFeature, VoiceAssistantState};
use ucr_integration::setup::{Field, Form};
use ucr_integration::voice::{VoiceError, VoiceSession};
use ucr_integration::{DeviceState, DriverMetadata, Error, Integration};

/// One voice command, from the first word to the answer.
async fn session(mut session: VoiceSession) -> Result<(), VoiceError> {
    let audio = session.audio();
    info!(?audio, profile = session.profile_id(), "voice command");

    // A real driver connects to its assistant here and passes every chunk on, for example
    // with `send_binary` of ucr-ws-client, which takes the chunk without copying it.
    let mut bytes = 0;
    while let Some(chunk) = session.next_chunk().await? {
        bytes += chunk.len();
    }
    if bytes == 0 {
        return Err(VoiceError::no_text_recognized("I heard nothing."));
    }

    let bytes_per_second = audio.sample_rate as usize * usize::from(audio.channels) * 2;
    let seconds = bytes as f64 / bytes_per_second as f64;
    session
        .transcript("(this assistant does not understand words)")
        .await?;
    session
        .text_response(true, format!("I heard {seconds:.1} seconds of audio."))
        .await
}

#[tokio::main]
async fn main() -> Result<(), Error> {
    // The level is info, or what the environment variable `UC_LOG_LEVEL` says.
    ucr_integration::logging::init();

    let metadata =
        DriverMetadata::new("voice-example", "Voice example", env!("CARGO_PKG_VERSION"))?
            // Its own port, so that several examples can run and be configured at once.
            .with_port(9099)
            // The first page of the setup: the Remote keeps it until the version changes, so it
            // only says what the example does.
            .with_setup_form(Form::new("Voice example").field(Field::label(
                "info",
                "About this example",
                "A voice assistant that understands nothing, but tells how much it heard.",
            )));
    let integration = Integration::builder(metadata).bind().await?;
    let handle = integration.handle();
    info!("listening on {}", integration.local_addr());

    let assistant = VoiceAssistant::entity("voice.listener", "Listener")
        .with_features([
            VoiceAssistantFeature::Transcription,
            VoiceAssistantFeature::ResponseText,
        ])
        .with_attributes(VoiceAssistantState::On);
    handle.add_voice_assistant(assistant, session).await?;
    handle.set_device_state(DeviceState::Connected).await?;

    // Until Ctrl-C or SIGTERM.
    integration.run_until_shutdown().await
}
