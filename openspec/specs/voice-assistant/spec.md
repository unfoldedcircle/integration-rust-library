# voice-assistant Specification

## Purpose

Brings a voice command, spoken into a Remote, to the driver code that passes it to a voice
assistant, and brings the assistant's answers back to that Remote.

## Requirements

### Requirement: A voice command starts a session
The driver SHALL answer `entity_command` with `cmd_id` `voice_start` for a voice assistant
entity with a `result` response with code 200 at once, and call the entity's voice handler with
a session that has the session id, the audio format, the profile and whether a speech response
is wanted. Parameters that are missing SHALL have the defaults: 16000 Hz, one channel, 16-bit
signed samples.

#### Scenario: Starting a voice command
- **WHEN** a Remote sends `voice_start` with session id 8 and a sample rate of 8000
- **THEN** it receives `result` with code 200 and the handler is called with session id 8 and 8000 Hz

### Requirement: Invalid voice commands are rejected
The driver SHALL answer `voice_start` without a session id with code 400, any other command
for a voice assistant entity with code 501, and `voice_start` of another Remote while a session
of that entity is running with code 503. In none of these cases SHALL the handler be called.

#### Scenario: A second command while one is running
- **WHEN** a Remote sends `voice_start` for an entity whose session another Remote started and is still running
- **THEN** it receives `result` with code 503 and the running session is not disturbed

### Requirement: The Remote is told when the driver is ready
The driver SHALL send `assistant_event` of type `ready` with the entity id and session id to
the Remote that started the session when the handler says it is ready, and at the latest when
the handler first asks for audio.

#### Scenario: Reading audio without saying ready
- **WHEN** the handler asks for the first audio chunk without having said that it is ready
- **THEN** the Remote receives `assistant_event` `ready` before any audio is delivered

### Requirement: Audio reaches the handler in order
The driver SHALL deliver the samples of every `RemoteVoiceData` message with the session id
of a running session, sent by the Remote that started it, to the handler in the order they
arrived, and tell the handler that the audio has ended when `RemoteVoiceEnd` arrives. Messages
for a session that does not exist SHALL be ignored.

#### Scenario: A voice command
- **WHEN** the Remote sends `RemoteVoiceBegin`, three `RemoteVoiceData` messages and `RemoteVoiceEnd`
- **THEN** the handler reads the three chunks in order and then the end of the audio

### Requirement: The announced audio format is checked
When `RemoteVoiceBegin` announces channels, a sample rate or a sample format other than those of
`voice_start`, or an audio format other than PCM, the driver SHALL end the session with
`assistant_event` of type `error` and code `INVALID_AUDIO`, and the handler's request for audio
SHALL fail. Channels that are not set or 0, in `voice_start` or in `RemoteVoiceBegin`, SHALL be
taken as 1, and an audio format that is not set SHALL be taken as PCM, the documented defaults.

#### Scenario: Another sample rate
- **WHEN** `voice_start` named 16000 Hz and `RemoteVoiceBegin` announces 8000 Hz
- **THEN** the Remote receives the `error` event with code `INVALID_AUDIO`

#### Scenario: Channels not set
- **WHEN** `voice_start` names one channel and `RemoteVoiceBegin` has `channels` 0
- **THEN** the session goes on and the audio reaches the handler

#### Scenario: Another audio format
- **WHEN** `RemoteVoiceBegin` announces an audio format other than PCM
- **THEN** the Remote receives the `error` event with code `INVALID_AUDIO` and the handler receives no audio

### Requirement: The handler reports what the assistant understood and did
The driver SHALL send `assistant_event` of type `stt_response` with the text, `text_response`
with the text and whether the action succeeded, and `speech_response` with a URL and a MIME type
when the handler reports them, each with the entity id and session id.

#### Scenario: A transcript
- **WHEN** the handler reports the transcript "turn on the light"
- **THEN** the Remote receives `assistant_event` `stt_response` with that text

### Requirement: The result of the handler ends the session
When the handler returns success, the driver SHALL send `assistant_event` of type
`finished`. When it returns an error, panics, or does not return within the session timeout,
the driver SHALL send type `error` with the code of the error, `UNEXPECTED_ERROR` for a
panic and `TIMEOUT` for the timeout. The session timeout is the `timeout` of `voice_start` in
seconds, or else 30 seconds.

#### Scenario: The assistant cannot be reached
- **WHEN** the handler returns the service-unavailable error
- **THEN** the Remote receives `assistant_event` `error` with code `SERVICE_UNAVAILABLE`

#### Scenario: A handler that hangs
- **WHEN** the handler has not returned when the session timeout is over
- **THEN** the Remote receives `assistant_event` `error` with code `TIMEOUT` and a new session can be started

### Requirement: Waiting audio is bounded
The driver SHALL keep at most 64 audio chunks waiting for a handler. When more arrive, it
SHALL end the session with `assistant_event` of type `error` and code `UNEXPECTED_ERROR`
instead of dropping audio silently.

#### Scenario: A handler that does not read
- **WHEN** 65 audio chunks arrive while the handler reads none
- **THEN** the session ends with an `error` event

### Requirement: A session ends with its Remote
When the connection of the Remote that started a session ends, the driver SHALL fail the
handler's requests for audio as aborted, send no further events for the session, and stop a
handler that has not returned after 5 seconds.

#### Scenario: The Remote disconnects while speaking
- **WHEN** the connection ends while the handler waits for audio
- **THEN** the handler's request for audio fails as aborted

### Requirement: A new session of the same Remote replaces the running one
When the Remote that started a running session sends `voice_start` for the same entity again,
the driver SHALL end the running session as if its Remote had disconnected, log a warning, and
start the new session.

#### Scenario: Two voice commands in a row
- **WHEN** a Remote sends `voice_start` with session 9 while its session 8 of the same entity runs
- **THEN** the handler of session 8 is aborted without events to the Remote, and session 9 starts

### Requirement: A handler can wait for the abort of its session
A voice handler SHALL be able to wait until its session is aborted, to end other work at once.

#### Scenario: Waiting for an assistant
- **WHEN** a handler waits for its assistant and the Remote disconnects
- **THEN** the handler learns that the session was aborted
