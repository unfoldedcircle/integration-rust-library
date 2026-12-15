# Voice assistants

A voice assistant entity takes voice commands. The user holds the voice button of the Remote and speaks, the Remote
sends the audio to the driver, and the driver passes it on to its assistant. The driver then reports what the assistant
understood and did, and the Remote shows it.

The entity types are in `ucr_integration::entity`, the session types in `ucr_integration::voice`. What all entities
share, such as the id, the name and updates, is in [Entities](entities.md).

## The voice assistant entity

`VoiceAssistant::entity(id, name)` defines the entity. From the crate documentation:

```rust
use ucr_integration::entity::{VoiceAssistant, VoiceAssistantFeature, VoiceAssistantState};
use ucr_integration::voice::{AudioConfig, SampleFormat, VoiceProfile};

let assistant = VoiceAssistant::entity("voice.home", "Home assistant")
    .with_features([VoiceAssistantFeature::Transcription, VoiceAssistantFeature::ResponseText])
    .with_audio(AudioConfig::new(1, 16000, SampleFormat::I16))
    .with_profiles([VoiceProfile::new("en", "English"), VoiceProfile::new("de", "Deutsch")])
    .with_preferred_profile("en")
    .with_attributes(VoiceAssistantState::On);
```

| Method | Sets |
| --- | --- |
| `with_features(features)` | what the assistant reports back; replaces the features set before |
| `with_audio(audio)` | the audio format the driver wants |
| `with_profiles(profiles)` | the profiles the user can choose from |
| `with_preferred_profile(id)` | the profile that is used unless the user chooses another |

The features are `VoiceAssistantFeature`:

| Feature | The assistant reports |
| --- | --- |
| `Transcription` | the words it understood |
| `ResponseText` | a text about what it did |
| `ResponseSpeech` | a spoken answer about what it did |

Without features a voice command is sent, and its result is only seen or heard on the device.

**The audio format.** `AudioConfig::new(channels, sample_rate, sample_format)` is uncompressed PCM. A driver can ask for
1 or 2 channels, and a sample rate of 8000, 11025, 16000, 22050, 24000, 44100 or 48000 Hz. The sample formats are
`I8`, `I16`, `I32`, `U8`, `U16`, `U32` and `F32` of `SampleFormat`, little endian. `AudioConfig::default()` is what a
Remote sends unless the entity asks for something else: one channel, 16000 Hz, `I16`. A Remote that cannot provide the
format the driver asked for sends the default.

**Profiles.** A `VoiceProfile` is a way to use the assistant that the user can choose, such as a language or a
processing pipeline. It has an id and a name of 1 to 50 characters. `language` sets the language code it recognizes,
and `features` sets features that differ from those of the entity:

```rust
let profile = VoiceProfile::new("de-local", "Deutsch, lokal")
    .language("de")
    .features([VoiceAssistantFeature::Transcription]);
```

**Attributes.** The only attribute is the state, a `VoiceAssistantState`: `On` (ready for voice commands), `Off` (the
device is there, but takes no voice commands at the moment), `Unavailable` and `Unknown`. A state can be used wherever
a `VoiceAssistantUpdate` is expected, so `assistant.update(VoiceAssistantState::Off)` works as for other entities.

## The handler

A voice assistant has no commands for a `CommandHandler`. It is added with
`add_voice_assistant(entity, handler)` of `IntegrationHandle` or `DeviceHandle`, and a `VoiceHandler`. Like
`add_entity`, it returns an `EntityHandle`. An async function that takes a `VoiceSession` and returns
`Result<(), VoiceError>` is a handler. From the example
[`voice`](https://github.com/unfoldedcircle/integration-rust-library/blob/main/crates/ucr-integration/examples/voice.rs):

```rust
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
```

```rust
let assistant = VoiceAssistant::entity("voice.listener", "Listener")
    .with_features([
        VoiceAssistantFeature::Transcription,
        VoiceAssistantFeature::ResponseText,
    ])
    .with_attributes(VoiceAssistantState::On);
handle.add_voice_assistant(assistant, session).await?;
```

The library calls the handler once per voice command, on a task of its own. Don't block the thread in it. A handler that
needs state of its own is a closure that clones it, as in the tests:
`move |session| assistant(session, for_handler.clone())`.

## A session

**The start.** The Remote sends the command `voice_start`. The driver answers it at once, and then calls the handler
with a `VoiceSession`:

| Method | Returns |
| --- | --- |
| `entity_id()` | the id of the voice assistant entity |
| `session_id()` | the id the Remote gave the session |
| `audio()` | the `AudioConfig` of the audio the Remote sends |
| `profile_id()` | the profile the user chose, if the entity has profiles |
| `wants_speech_response()` | whether the Remote wants a spoken answer |

Parameters the Remote leaves out have the defaults of `AudioConfig::default()`. The format of a session is the one of
`audio()`, not the one the entity asked for.

**Ready.** The Remote starts to record only after the driver is ready, and shows the user that it listens. `ready()`
tells it. Calling it is optional: the first `next_chunk()` does it. Call `ready()` earlier if the driver has something
to do between being ready and reading. A release of the voice button before the driver is ready does not reach the
driver.

**The audio.** `next_chunk()` waits for the next chunk: raw samples in the format of `audio()`, as `bytes::Bytes`,
usually 100 to 200 milliseconds of audio. It returns `None` when the user has released the voice button and all audio
was read, and `None` again on every later call. A session without audio shows an error on the device; a handler that
must not start its assistant for such a command waits for the first chunk before it starts it.

The Remote announces the format before the audio. When it announces another format than the one of `voice_start`, the
session ends with the error `INVALID_AUDIO`, and the handler's next request for audio fails.

**What the driver reports.** Each call sends an `assistant_event` to the Remote that started the session:

| Method | Event | Reports |
| --- | --- | --- |
| `ready()` | `ready` | the driver is ready for the audio |
| `transcript(text)` | `stt_response` | the words the assistant understood |
| `text_response(success, text)` | `text_response` | what the assistant did, as a text, and whether it succeeded |
| `speech_response(url, mime_type)` | `speech_response` | an audio file the Remote fetches and plays, see below |

The URL of a spoken answer is the address of an audio file the Remote can fetch and play, and the MIME type is its type,
for example `audio/mpeg`.

**The end.** The session ends when the handler returns:

- `Ok(())` sends the event `finished`.
- An error sends the event `error` with the code and the message of the `VoiceError`. The Remote shows it.
- A panic is caught and sends `error` with `UNEXPECTED_ERROR`. This needs unwinding: built with `panic = "abort"`, the
  driver ends instead.
- A handler that runs longer than the session timeout is dropped, and the Remote gets `error` with `TIMEOUT`.

| `VoiceError` | Code | Meaning |
| --- | --- | --- |
| `service_unavailable(message)` | `SERVICE_UNAVAILABLE` | the assistant cannot be reached |
| `invalid_audio(message)` | `INVALID_AUDIO` | the audio cannot be used |
| `no_text_recognized(message)` | `NO_TEXT_RECOGNIZED` | no speech was recognized in the audio |
| `intent_failed(message)` | `INTENT_FAILED` | the assistant understood the words but could not act on them |
| `tts_failed(message)` | `TTS_FAILED` | the spoken answer could not be produced |
| `timeout(message)` | `TIMEOUT` | the assistant did not answer in time |
| `unexpected(message)` | `UNEXPECTED_ERROR` | any other failure |
| `aborted()` | `UNEXPECTED_ERROR` | the session was ended |

`kind()` returns the reason as a `VoiceErrorKind`, `message()` the message.

**The Remote ends it.** A session is aborted when its Remote disconnects, or when the same Remote starts a new session
for the entity. The library also aborts it after an `INVALID_AUDIO` error or when the audio is not read (see
[Limits](#limits)). Then `next_chunk()` and the reports fail with an error of the kind `VoiceErrorKind::Aborted`, and
nothing the handler reports or returns reaches the Remote anymore. A handler that has not returned 5 seconds after the
abort is dropped.

A handler that waits for something else, such as the answer of its assistant, ends that at once with `aborted()` of the
session. A connection to a device that needs a clean end is closed before the handler returns. From the crate
documentation:

```rust
let answer = tokio::select! {
    () = session.aborted() => return Err(VoiceError::aborted()),
    answer = ask_assistant() => answer?,
};
session.text_response(true, answer).await
```

## Limits

| Limit | Value | When it is reached |
| --- | --- | --- |
| Audio waiting for the handler | 64 chunks | the session ends with `error` and `UNEXPECTED_ERROR` |
| Session timeout | `timeout` of `voice_start` in seconds, else 30 | the handler is dropped, the Remote gets `TIMEOUT` |
| Time to return after an abort | 5 seconds | the handler is dropped |
| Sessions per entity | one | `voice_start` of another Remote is answered with 503 |

Audio is not dropped silently: when a 65th chunk arrives that the handler has not read, the session ends. So read the
audio without delay, and pass each chunk on as it comes.

**The start acknowledgement.** The Remote waits at most 2 seconds for the answer to `voice_start`, so the driver answers
with code 200 before it calls the handler, not after. A handler can connect to its assistant before it is ready: the
Remote starts to record only after `ready`. The driver answers `voice_start` without a session id, or with a sample
format that does not exist, with 400, and any other command for the entity with 501. In none of these cases is the
handler called.

When the Remote that started a session sends `voice_start` for the same entity again, the running session is aborted
without events, a warning is logged, and the new session starts.

## Testing with the simulator

`RemoteSimulator` of `ucr-integration-testing` plays the Remote, see [Testing a driver](testing.md). A voice session is
a `voice_start` command, and then the audio as binary messages:

| Call | Sends |
| --- | --- |
| `voice_begin(session_id, channels, sample_rate, sample_format)` | the announcement of the PCM audio |
| `voice_data(session_id, samples)` | audio samples |
| `voice_end(session_id)` | the end of the audio, as when the user releases the voice button |

The sample format is given by its name, for example `"I16"`.

From
[`tests/voice.rs`](https://github.com/unfoldedcircle/integration-rust-library/blob/main/crates/ucr-integration/tests/voice.rs):

```rust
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
```

`voice_start` and `assistant_event` are helpers of the test. The first builds the `entity_command`:

```rust
fn voice_start(params: Value) -> Option<Value> {
    Some(json!({
        "entity_type": "voice_assistant",
        "entity_id": "voice.assistant",
        "cmd_id": "voice_start",
        "params": params
    }))
}
```

The second waits with `expect_event("assistant_event")` and returns its `msg_data`. The same file tests the errors, the
timeout (with `"timeout": 1` in `voice_start`), a handler that stops reading, and a Remote that disconnects.
