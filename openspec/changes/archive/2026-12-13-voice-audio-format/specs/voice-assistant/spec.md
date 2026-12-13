## MODIFIED Requirements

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
