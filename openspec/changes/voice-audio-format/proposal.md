# Proposal

## Why

`RemoteVoiceBegin` announces how the audio is encoded. The driver read its channels, sample rate
and sample format, but not `format`, which tells PCM from other codecs (issue #23). Today only
PCM is defined, so nothing breaks yet; if a later Remote sends another codec, the handler would
get its bytes as PCM samples, which an assistant hears as noise, with nothing in the log. An
unknown sample format already ends the session; an unknown codec must as well.

The issue also asks how a handler can see that the user released the voice button before the
driver is ready. The Remote does not record before the driver is ready and does not pass such a
release on, so the SDK cannot report it; the handler docs now say how a driver avoids starting
an assistant without audio.

## What Changes

- A `format` of `RemoteVoiceBegin` that is set and is not PCM counts as an unknown audio format:
  the session ends with `INVALID_AUDIO`, as for an unknown sample format.
- The `VoiceHandler` docs: wait for the first chunk before starting an assistant that must not
  run without audio.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `voice-assistant`: the audio format of `RemoteVoiceBegin` is checked.

## Impact

- Integration API: no change for today's Remotes, which send PCM or no format.
- No new crates, no public API change.
