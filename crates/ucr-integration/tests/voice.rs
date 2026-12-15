//! Capability `voice-assistant`.

mod common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::Driver;
use serde_json::{Value, json};
use ucr_integration::Error;
use ucr_integration::entity::{VoiceAssistant, VoiceAssistantFeature, VoiceAssistantState};
use ucr_integration::voice::{AudioConfig, SampleFormat, VoiceError, VoiceErrorKind, VoiceSession};
use ucr_integration_testing::RemoteSimulator;

const SILENCE: Duration = Duration::from_millis(100);

/// What the handler saw of its sessions.
#[derive(Clone, Default)]
struct Seen(Arc<Mutex<Vec<String>>>);

impl Seen {
    fn note(&self, what: impl Into<String>) {
        self.0.lock().unwrap().push(what.into());
    }

    fn all(&self) -> Vec<String> {
        self.0.lock().unwrap().clone()
    }

    /// Waits until the handler has noted something that contains `what`.
    async fn wait_for(&self, what: &str) {
        for _ in 0..200 {
            if self.all().iter().any(|note| note.contains(what)) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("the handler never noted `{what}`: {:?}", self.all());
    }
}

/// An assistant that hears the audio and answers according to its first byte.
async fn assistant(mut session: VoiceSession, seen: Seen) -> Result<(), VoiceError> {
    let audio = session.audio();
    seen.note(format!(
        "start {} session={} {}Hz {:?} profile={:?} speech={}",
        session.entity_id(),
        session.session_id(),
        audio.sample_rate,
        audio.sample_format,
        session.profile_id(),
        session.wants_speech_response()
    ));
    if session.profile_id() == Some("idle") {
        // An assistant that is not ready for audio yet, and not done either.
        std::future::pending::<()>().await;
    }

    let mut heard = Vec::new();
    loop {
        match session.next_chunk().await {
            Ok(Some(chunk)) => {
                seen.note(format!("chunk {:?}", &chunk[..]));
                heard.extend_from_slice(&chunk);
            }
            Ok(None) => break,
            Err(error) => {
                seen.note(format!("failed {:?}", error.kind()));
                return Err(error);
            }
        }
        if heard.first() == Some(&9) {
            // An assistant that stops reading.
            seen.note("stalled");
            std::future::pending::<()>().await;
        }
    }
    match heard.first() {
        Some(1) => return Err(VoiceError::service_unavailable("the assistant is offline")),
        Some(2) => panic!("the handler panics"),
        Some(3) => std::future::pending::<()>().await,
        _ => {}
    }
    session.transcript("turn on the light").await?;
    session
        .text_response(true, format!("heard {} bytes", heard.len()))
        .await?;
    session
        .speech_response("http://host/answer.mp3", "audio/mpeg")
        .await
}

async fn driver() -> (Driver, Seen) {
    let driver = Driver::start().await;
    let seen = Seen::default();
    let for_handler = seen.clone();
    let entity = VoiceAssistant::entity("voice.assistant", "Assistant")
        .with_features([VoiceAssistantFeature::Transcription])
        .with_audio(AudioConfig::new(1, 16000, SampleFormat::I16))
        .with_attributes(VoiceAssistantState::On);
    driver
        .handle
        .add_voice_assistant(entity, move |session| {
            assistant(session, for_handler.clone())
        })
        .await
        .unwrap();
    (driver, seen)
}

#[tokio::test]
async fn an_invalid_voice_assistant_is_not_added() {
    let driver = Driver::start().await;
    let invalid = [
        (AudioConfig::new(3, 16000, SampleFormat::I16), "channels"),
        (AudioConfig::new(1, 12345, SampleFormat::I16), "sample rate"),
    ];
    for (audio, named) in invalid {
        let entity = VoiceAssistant::entity("voice.assistant", "Assistant").with_audio(audio);
        let error = driver
            .handle
            .add_voice_assistant(entity, |session| assistant(session, Seen::default()))
            .await
            .unwrap_err();
        assert!(matches!(error, Error::InvalidEntity(_)), "{error}");
        assert!(error.to_string().contains(named), "{error}");
    }
}

fn voice_start(params: Value) -> Option<Value> {
    Some(json!({
        "entity_type": "voice_assistant",
        "entity_id": "voice.assistant",
        "cmd_id": "voice_start",
        "params": params
    }))
}

/// Starts a session with the id 8 and waits until the driver is ready for the audio.
async fn start(remote: &mut RemoteSimulator) {
    let command = voice_start(json!({ "session_id": 8 }));
    let response = remote.request("entity_command", command).await.unwrap();
    assert_eq!(response["code"], 200);
    assert_eq!(assistant_event(remote).await["type"], "ready");
}

/// The data of the next `assistant_event`.
async fn assistant_event(remote: &mut RemoteSimulator) -> Value {
    let event = remote.expect_event("assistant_event").await.unwrap();
    assert_eq!(event["cat"], "ENTITY");
    assert_eq!(event["msg_data"]["entity_id"], "voice.assistant");
    event["msg_data"].clone()
}

#[tokio::test]
async fn a_voice_command_from_the_first_word_to_the_answer() {
    let (driver, seen) = driver().await;
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();

    // The entity is offered with what the driver said about it.
    let response = remote
        .request("get_available_entities", None)
        .await
        .unwrap();
    let entity = &response["msg_data"]["available_entities"][0];
    assert_eq!(entity["entity_type"], "voice_assistant");
    assert_eq!(entity["features"], json!(["transcription"]));
    assert_eq!(
        entity["options"]["audio_cfg"],
        json!({ "channels": 1, "sample_rate": 16000, "sample_format": "I16" })
    );

    let command = voice_start(json!({
        "session_id": 8,
        "audio_cfg": { "channels": 1, "sample_rate": 8000, "sample_format": "I16" },
        "speech_response": true,
        "profile_id": "de"
    }));
    let response = remote.request("entity_command", command).await.unwrap();
    assert_eq!(
        (&response["msg"], &response["code"]),
        (&json!("result"), &json!(200))
    );
    // The handler asks for audio without having said that it is ready.
    assert_eq!(
        assistant_event(&mut remote).await,
        json!({ "type": "ready", "entity_id": "voice.assistant", "session_id": 8 })
    );

    remote.voice_begin(8, 1, 8000, "I16").await.unwrap();
    for chunk in [[7u8, 1], [7, 2], [7, 3]] {
        remote.voice_data(8, &chunk).await.unwrap();
    }
    remote.voice_end(8).await.unwrap();

    let event = assistant_event(&mut remote).await;
    assert_eq!(event["type"], "stt_response");
    assert_eq!(event["data"], json!({ "text": "turn on the light" }));
    let event = assistant_event(&mut remote).await;
    assert_eq!(event["type"], "text_response");
    assert_eq!(
        event["data"],
        json!({ "success": true, "text": "heard 6 bytes" })
    );
    let event = assistant_event(&mut remote).await;
    assert_eq!(event["type"], "speech_response");
    assert_eq!(
        event["data"],
        json!({ "url": "http://host/answer.mp3", "mime_type": "audio/mpeg" })
    );
    assert_eq!(
        assistant_event(&mut remote).await,
        json!({ "type": "finished", "entity_id": "voice.assistant", "session_id": 8 })
    );

    assert_eq!(
        seen.all(),
        [
            "start voice.assistant session=8 8000Hz I16 profile=Some(\"de\") speech=true",
            "chunk [7, 1]",
            "chunk [7, 2]",
            "chunk [7, 3]",
        ]
    );
}

#[tokio::test]
async fn invalid_voice_commands_are_rejected() {
    let (driver, seen) = driver().await;
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();

    let response = remote
        .request("entity_command", voice_start(json!({})))
        .await
        .unwrap();
    assert_eq!(response["code"], 400);
    let command = json!({ "entity_id": "voice.assistant", "cmd_id": "on" });
    let response = remote
        .request("entity_command", Some(command))
        .await
        .unwrap();
    assert_eq!(response["code"], 501);
    assert!(seen.all().is_empty());

    // Another Remote while a session is running.
    start(&mut remote).await;
    let mut other = RemoteSimulator::connect(driver.addr).await.unwrap();
    let another = voice_start(json!({ "session_id": 9 }));
    let response = other.request("entity_command", another).await.unwrap();
    assert_eq!(response["code"], 503);
    // The running session is not disturbed.
    remote.voice_data(8, &[7]).await.unwrap();
    remote.voice_end(8).await.unwrap();
    assert_eq!(assistant_event(&mut remote).await["type"], "stt_response");
}

#[tokio::test]
async fn a_new_session_of_the_same_remote_replaces_the_running_one() {
    let (driver, seen) = driver().await;
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();
    start(&mut remote).await;

    let another = voice_start(json!({ "session_id": 9 }));
    let response = remote.request("entity_command", another).await.unwrap();
    assert_eq!(response["code"], 200);
    // The next event is for the new session: the old one ends without events.
    let ready = assistant_event(&mut remote).await;
    assert_eq!(
        (ready["type"].clone(), ready["session_id"].clone()),
        (json!("ready"), json!(9))
    );
    remote.voice_data(9, &[7]).await.unwrap();
    remote.voice_end(9).await.unwrap();
    assert_eq!(assistant_event(&mut remote).await["session_id"], 9);
    // The old handler's request for audio failed.
    assert!(
        seen.all().contains(&"failed Aborted".to_owned()),
        "{:?}",
        seen.all()
    );
}

#[tokio::test]
async fn audio_of_another_format_ends_the_session() {
    let (driver, seen) = driver().await;
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();
    start(&mut remote).await;

    // `voice_start` named no format, so 16000 Hz applies.
    remote.voice_begin(8, 1, 8000, "I16").await.unwrap();
    let event = assistant_event(&mut remote).await;
    assert_eq!(event["type"], "error");
    assert_eq!(event["data"]["code"], "INVALID_AUDIO");
    seen.wait_for("failed Aborted").await;

    // Audio for a session that is over is ignored, and a new session can start.
    remote.voice_data(8, &[7]).await.unwrap();
    remote.expect_silence(SILENCE).await.unwrap();
    start(&mut remote).await;
}

#[tokio::test]
async fn failures_of_the_handler_are_reported() {
    let (driver, _) = driver().await;
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();

    // An error, and a panic.
    for (first_byte, code) in [(1, "SERVICE_UNAVAILABLE"), (2, "UNEXPECTED_ERROR")] {
        start(&mut remote).await;
        remote.voice_data(8, &[first_byte]).await.unwrap();
        remote.voice_end(8).await.unwrap();
        let event = assistant_event(&mut remote).await;
        assert_eq!(event["type"], "error");
        assert_eq!(event["data"]["code"], code);
    }
    let event_message = "the assistant is offline";
    start(&mut remote).await;
    remote.voice_data(8, &[1]).await.unwrap();
    remote.voice_end(8).await.unwrap();
    assert_eq!(
        assistant_event(&mut remote).await["data"]["message"],
        event_message
    );
}

#[tokio::test]
async fn a_handler_that_hangs_is_ended_by_the_session_timeout() {
    let (driver, _) = driver().await;
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();

    let command = voice_start(json!({ "session_id": 8, "timeout": 1 }));
    let response = remote.request("entity_command", command).await.unwrap();
    assert_eq!(response["code"], 200);
    assert_eq!(assistant_event(&mut remote).await["type"], "ready");
    remote.voice_data(8, &[3]).await.unwrap();
    remote.voice_end(8).await.unwrap();

    let event = assistant_event(&mut remote).await;
    assert_eq!(event["type"], "error");
    assert_eq!(event["data"]["code"], "TIMEOUT");
    start(&mut remote).await;
}

#[tokio::test]
async fn audio_that_is_not_read_ends_the_session() {
    let (driver, seen) = driver().await;
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();
    start(&mut remote).await;

    // The handler takes the first chunk and then stops reading: 64 more can wait.
    remote.voice_data(8, &[9]).await.unwrap();
    seen.wait_for("stalled").await;
    for _ in 0..64 {
        remote.voice_data(8, &[0]).await.unwrap();
    }
    remote.expect_silence(SILENCE).await.unwrap();

    remote.voice_data(8, &[0]).await.unwrap();
    let event = assistant_event(&mut remote).await;
    assert_eq!(event["type"], "error");
    assert_eq!(event["data"]["code"], "UNEXPECTED_ERROR");
}

#[tokio::test]
async fn a_session_ends_with_its_remote() {
    let (driver, seen) = driver().await;
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();
    start(&mut remote).await;
    remote.voice_data(8, &[7]).await.unwrap();
    seen.wait_for("chunk [7]").await;

    remote.close().await;
    seen.wait_for("failed Aborted").await;
    assert_eq!(VoiceError::aborted().kind(), VoiceErrorKind::Aborted);

    // The entity is free for another Remote.
    let mut other = RemoteSimulator::connect(driver.addr).await.unwrap();
    start(&mut other).await;
}

#[tokio::test]
async fn audio_belongs_to_the_remote_that_started_the_session() {
    let (driver, seen) = driver().await;
    let mut speaker = RemoteSimulator::connect(driver.addr).await.unwrap();
    let mut other = RemoteSimulator::connect(driver.addr).await.unwrap();
    start(&mut speaker).await;

    other.voice_data(8, &[5]).await.unwrap();
    // A frame that is no protobuf counts as malformed, but has no id to answer.
    other.send_binary(b"junk".to_vec()).await.unwrap();
    other.expect_silence(SILENCE).await.unwrap();

    speaker.voice_data(8, &[7]).await.unwrap();
    speaker.voice_end(8).await.unwrap();
    assert_eq!(assistant_event(&mut speaker).await["type"], "stt_response");
    assert!(
        !seen.all().iter().any(|note| note == "chunk [5]"),
        "{:?}",
        seen.all()
    );
    // The events of the session go to the Remote that started it.
    other.expect_silence(SILENCE).await.unwrap();
}
