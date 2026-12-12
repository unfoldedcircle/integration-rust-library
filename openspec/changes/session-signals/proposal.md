# Proposal

## Why

Three points from issues #22 and #23, about what a flow or a handler learns of its session:

- A setup question is not cancel safe. A flow that gives up a question, for example with a
  timeout around `confirm`, and asks the next one, gets the late answer to the page it gave up:
  wrong values, or `Aborted` if the kinds differ. The real answer is then lost.
- A voice handler cannot wait for the abort of its session, although `SetupContext` can; the
  signal exists but only `next_chunk` uses it.
- A second `voice_start` of the same Remote for the same entity is answered with 503. A Remote
  should not send it, but this cannot be guaranteed, and the user then has no voice command at
  all. The maintainers decided: end the old session, start the new one, log it.

## What Changes

- Setup pages are numbered by the context; an answer carries the number of its page, and the
  context drops answers to pages it gave up.
- `VoiceSession::aborted()`, as `SetupContext::aborted()`.
- `voice_start` of the Remote that runs a session of the entity aborts that session without
  events, logs a warning and starts the new one. Another Remote still gets 503.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `driver-setup`: cancel-safe questions.
- `voice-assistant`: replacing a session; the abort signal.

## Impact

- Public API: `VoiceSession::aborted()` (additive).
- No new crates, no change on the wire.
