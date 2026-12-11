# Design

## Context

Current State Analysis, measured at commit `3fbd030` (`feat/runtime-services`):

- Binary WebSocket frames are logged and dropped (`transport.rs`, the `Message::Binary` arm of
  the connection loop).
- `entity_command` is dispatched to the lane of the entity, where a typed `CommandHandler` runs
  under the command deadline; the `result` response is sent when the handler returns
  (`engine/core.rs`, `R2Request::EntityCommand`; `entity/worker.rs`).
- Driver code that outlives a request exists for setup: a task per setup with a reply queue and
  a cancellation token (`setup/mod.rs`, `spawn`, `run`).
- `uc_api` has `AssistantEvent` and, behind its `prost` feature, the generated
  `intg::proto::IntegrationMessage` with `Bytes` samples. Its `AudioConfiguration` JSON type has
  no `I8`/`U8` sample format, which the protobuf enum has.
- 169 unit tests, 76 end-to-end tests.

A voice command does not fit the command path: its `result` has to be sent within 2 seconds,
before any audio, and the handler then runs for the length of the command, far beyond the
command deadline, while the lane must stay free.

## Goals / Non-Goals

**Goals:**

- One function per voice session, with the audio as a sequence it reads.
- No audio copied on its way from the socket to the handler.
- No silent loss: a handler that falls behind gets an error.

**Non-Goals:**

- Decoding, resampling or converting audio.
- Playing the speech response: the Remote fetches the URL.

## Decisions

### Public API

```rust
// ucr_integration::voice
pub trait VoiceHandler: Send + Sync + 'static {
    fn session(&self, session: VoiceSession) -> impl Future<Output = Result<(), VoiceError>> + Send;
}
// Also implemented for `Fn(VoiceSession) -> impl Future<Output = Result<(), VoiceError>> + Send`.

pub struct VoiceSession { /* ids, format, the way to the engine, the audio queue */ }
impl VoiceSession {
    pub fn entity_id(&self) -> &str;
    pub fn session_id(&self) -> u32;
    pub fn audio(&self) -> AudioConfig;
    pub fn profile_id(&self) -> Option<&str>;
    pub fn wants_speech_response(&self) -> bool;
    pub async fn ready(&mut self) -> Result<(), VoiceError>;
    pub async fn next_chunk(&mut self) -> Result<Option<Bytes>, VoiceError>;   // None: end of audio
    pub async fn transcript(&mut self, text: impl Into<String>) -> Result<(), VoiceError>;
    pub async fn text_response(&mut self, success: bool, text: impl Into<String>) -> Result<(), VoiceError>;
    pub async fn speech_response(&mut self, url: impl Into<String>, mime_type: impl Into<String>) -> Result<(), VoiceError>;
}

#[non_exhaustive] pub struct AudioConfig { pub channels: u8, pub sample_rate: u32, pub sample_format: SampleFormat }
#[non_exhaustive] pub enum SampleFormat { I8, I16, I32, U8, U16, U32, F32 }
pub struct VoiceProfile;            // VoiceProfile::new(id, name).language("de").features([..])
pub struct VoiceError;              // ::service_unavailable(msg), ::invalid_audio(msg), ::no_text_recognized(msg),
                                    // ::intent_failed(msg), ::tts_failed(msg), ::timeout(msg), ::unexpected(msg),
                                    // ::aborted(); .kind() -> VoiceErrorKind

// ucr_integration::entity
pub struct VoiceAssistant;          // VoiceAssistant::entity(id, name) -> Entity<VoiceAssistant>
impl Entity<VoiceAssistant> { with_features, with_audio(AudioConfig), with_profiles, with_preferred_profile }

impl IntegrationHandle {
    pub async fn add_voice_assistant(&self, entity: Entity<VoiceAssistant>, handler: impl VoiceHandler)
        -> Result<EntityHandle<VoiceAssistant>, Error>;
}   // and on DeviceHandle
```

```rust
async fn session(mut session: VoiceSession) -> Result<(), VoiceError> {
    let mut assistant = Assistant::connect(session.audio()).await
        .map_err(|e| VoiceError::service_unavailable(e.to_string()))?;
    while let Some(chunk) = session.next_chunk().await? {      // sends `ready` first
        assistant.send(chunk).await;
    }
    let answer = assistant.finish().await;
    session.transcript(answer.heard).await?;
    session.text_response(true, answer.said).await
}
```

Additive. `next_chunk` instead of a `Stream`: no trait of another crate in the signature, and
a `while let` loop reads the same.

Alternatives considered: the voice command as a command of the entity kind, delivered to a
`CommandHandler` (rejected: see Context); a global audio callback with a session id, as in the
Python library (rejected: the driver correlates two callbacks by hand).

### Where a session lives

```
Remote ─voice_start─▶ Core ─Effect::StartVoice─▶ engine ─spawns─▶ session task (driver code)
Remote ◀─result 200─┘                                               │ session.next_chunk()
Remote ◀─assistant_event(ready)── Core ◀─Input::VoiceEvent── engine queue ◀┘
Remote ─binary frame─▶ connection task (protobuf) ─Input::VoiceFrame─▶ Core ─Effect::VoiceAudio─▶ engine ─audio queue (64)─▶ next_chunk returns
                                                   Core ◀─Input::VoiceFinished(result)── session task ends
Remote ◀─assistant_event(finished | error)─┘
```

- `Core` knows which entities are voice assistants and holds `voice: BTreeMap<(conn,
  session_id), { entity_id, audio }>`. It answers `voice_start`, checks `RemoteVoiceBegin`,
  decides which frames belong to a session, and builds every `assistant_event`.
- The connection task decodes a binary frame with `prost` into the three message kinds; the
  samples stay a `Bytes` slice of the frame. A frame that does not decode counts as a malformed
  message.
- The engine keeps the voice handler of each voice entity and, per session, the audio queue
  and a cancellation token. `Effect::VoiceAudio` is a `try_send`; when the queue is full the
  engine reports it to the core, which ends the session with an error.
- The session task wraps the handler like the setup flow task: panic caught, the session
  timeout, and after an abort 5 seconds to return.

A voice entity has no command lane: the core answers its commands itself.

### Wire details

- `voice_start` parameters are read leniently with a local type, because the `uc_api` JSON
  type rejects the sample formats `I8` and `U8`.
- `assistant_event` uses `uc_api::intg::AssistantEvent`.
- Message tracing logs binary frames as their kind, session id and size, never the samples;
  data frames at trace level.

### Bounds

| Bound | Default | When exceeded |
|---|---|---|
| Audio chunks waiting per session | 64 | the session ends with an `error` event |
| Session timeout | `timeout` of `voice_start`, or 30 s | `error` event with `TIMEOUT`, the handler is dropped |
| Time for an aborted handler to return | 5 s | the handler is dropped |
| Sessions per entity | 1 | `voice_start` is answered with 503 |

## Risks / Trade-offs

Failure Mode Analysis (voice audio streaming, task lifecycle):

- [The handler reads slower than the audio arrives] → 64 chunks are 6 to 13 seconds of audio;
  beyond that the session ends with an error, visibly.
- [A Remote sends audio without `voice_start`, or for another Remote's session] → ignored: a
  session belongs to the connection that started it.
- [A Remote never sends `RemoteVoiceEnd`] → the session timeout.
- [The handler never returns] → the session timeout drops it.
- [A binary frame that is not a protobuf message] → counted as malformed; ten in a row close
  the connection (ws-server-core).
- [Audio is logged] → never: only sizes.
- [The entity is removed while a session runs] → the session runs to its end; no new one starts.

## Migration Plan

Nothing to migrate. Verification target: unit tests of the core (input → effects) and of the
session task with a channel in place of the engine; end-to-end tests with the Remote
simulator, which encodes the protobuf frames by hand so that the test does not share the
encoder with the library. Default features.

## Open Questions

- `api-model-rs`: add `I8` and `U8` to the JSON `SampleFormat`? Then the local parameter type
  can go.
