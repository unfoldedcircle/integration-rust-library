# Proposal

## Why

Four points from issues #21, #23 and #29, where the commands a handler receives differ from the
Integration API:

- The API asks an IR emitter that is sending one code to answer another with 409. A handler has
  no error for 409.
- The API says that without a `delay` the driver chooses a delay that suits the command. The
  library turns a missing `delay` into 0, so the driver cannot tell "no delay" from "0 ms".
- The check of the commands of buttons and pages and the command parser use different limits.
  A Remote's editor allows `repeat: 0`, which the parser answers with 400 at every press, while
  the check accepted delays the parser refuses.
- A `RemoteVoiceBegin` without channels has 0 channels in proto3, which differs from the
  session's format and ends the session with `INVALID_AUDIO`. The proto documents a default
  of 1.

The changes alter types a handler matches on, so they go in before the first release.

## What Changes

- `CommandError::Conflict` answers with 409 (`CONFLICT`). The documentation of
  `IrEmitterCommand::Send` says how a handler answers another code while one is sent.
- `RemoteCommand::Send` and `SendSequence` have `delay: Option<Duration>`; a missing delay is
  `None`. `hold` stays 0 when missing, as the API says.
- One set of limits for the command parser and the check of buttons and pages: `repeat` from 0
  to 1000, 0 taken as 1; `delay` and `hold` up to 60000 ms.
- Channels that are not set or 0 are taken as 1, in `voice_start` and in `RemoteVoiceBegin`.
- The comment on sequences says that a Remote sends a stored sequence as an array.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `entity-kinds`: remote command timing; the check uses the parser's limits.
- `entity-commands`: 409 conflict.
- `voice-assistant`: channels default to 1.

## Impact

- Public API: `CommandError::Conflict` (additive, the enum is `#[non_exhaustive]`);
  `RemoteCommand::{Send, SendSequence}::delay` is now `Option<Duration>` (breaking for handlers
  that read it).
- No new crates, no change on the wire.
