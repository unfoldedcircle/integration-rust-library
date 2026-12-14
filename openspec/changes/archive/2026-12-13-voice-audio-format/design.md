# Design

## Context

Current State Analysis, measured at commit `5b061a2` (`main`), paths relative to
`crates/ucr-integration/`:

- `protocol::voice::decode` (`src/protocol/voice.rs:89-115`) maps `AudioConfiguration` to
  `Announced::Format` from `channels`, `sample_rate` and `sample_format`, or to
  `Announced::Unknown` for a sample format it does not know. `format` is not read.
- The engine ends a session whose announced audio is `Unknown` or differs from `voice_start`
  with `INVALID_AUDIO` (`src/engine/core.rs:1087-1098`).
- The proto (`uc_api`, `voice.proto`): `AudioFormat { AUDIO_FORMAT_UNKNOWN = 0; PCM = 1; }`,
  "Optional. Default: PCM".

## Goals / Non-Goals

**Goals:** audio in another codec never reaches a handler as PCM.

**Non-Goals:** decoding other codecs; an `AudioConfig` field for the codec while only PCM exists.

## Decisions

### Not set is PCM

proto3 sends an unset enum as 0, `AUDIO_FORMAT_UNKNOWN`. The proto documents PCM as the default,
so 0 and `PCM` are PCM; every other value, also one this version does not know, is
`Announced::Unknown`, and the existing check ends the session.

### The early release is documented, not reported

The Remote starts recording only after the driver's `ready` and does not pass on a release
before it, so the SDK has nothing to report. The `VoiceHandler` docs tell a driver to wait for
the first chunk before it starts an assistant that must not run without audio.

## Verification

Unit test of `decode`: `format` 0 and `PCM` give the announced format, another value
`Announced::Unknown`.
