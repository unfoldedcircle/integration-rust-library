# Proposal

## Why

A Remote can send the audio of its microphone to a driver, which passes it to a voice
assistant or a voice-controlled device and reports back what was understood and done. The
Integration API spreads this over a JSON command, binary WebSocket frames with protobuf
messages, and JSON events. With the Python library a driver registers one global audio handler,
correlates it with the command handler through a session id, sends the `ready` event itself and
repeats entity and session ids in every event; when the driver reads too slowly, audio is
dropped silently. This change gives a driver one function per voice session.

## What Changes

- A voice assistant entity kind (`VoiceAssistant`) with its features, audio format, profiles and
  state.
- A `VoiceHandler` runs once per voice command: it receives a `VoiceSession` with the audio
  format and profile, reads the audio chunk by chunk, reports the transcript, the text response
  and the speech response, and returns. The library sends `ready`, `finished` and `error`.
- The library acknowledges `voice_start` at once, decodes the binary frames, routes the audio
  to the session of the Remote that sent it, checks the announced audio format, bounds the
  audio that waits for the handler, applies the session timeout, and ends the session when the
  Remote disconnects.
- `ucr-integration-testing`: the simulator can send the binary voice frames.
- Public API added: module `voice` with `VoiceHandler`, `VoiceSession`, `VoiceError`,
  `VoiceErrorKind`, `AudioConfig`, `SampleFormat`, `VoiceProfile`; entity kind
  `entity::VoiceAssistant` with `VoiceAssistantFeature`, `VoiceAssistantState`,
  `VoiceAssistantUpdate`; `IntegrationHandle::add_voice_assistant`,
  `DeviceHandle::add_voice_assistant`.

## Capabilities

### New Capabilities

- `voice-assistant`: voice commands from the microphone of a Remote to the driver and the
  driver's answers.

### Modified Capabilities

None.

## Impact

- Integration API 0.20.0: the command `voice_start`, the protobuf messages `RemoteVoiceBegin`,
  `RemoteVoiceData`, `RemoteVoiceEnd` in binary WebSocket frames
  (`integration-api/ucr_integration_voice.proto`), and the `assistant_event` event. A Remote
  that does not list the `voice_assistant` entity type is not offered the entity
  (entity-registry).
- New dependencies of `ucr-integration`, approved with the architecture plan: `prost`
  (Apache-2.0) and the `prost` feature of `uc_api` for the generated protobuf types; `bytes`
  (MIT) for audio chunks without copying. Binary frames were ignored before.
- `Bytes` of the `bytes` crate becomes part of the public API (`VoiceSession::next_chunk`). It
  is the type `ucr-ws-client` sends, so audio can be passed on without a copy.
