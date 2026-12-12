# Design

## Context

Current State Analysis, measured at commit `61347f3` (`main`), paths relative to
`crates/ucr-integration/src/`:

- `CommandError` maps to 400, 404, 408, 501, 503 and 500 (`entity/mod.rs:214-259`).
- `Remote::parse_command` turns a missing `delay` and `hold` into `Duration::ZERO` and accepts
  `repeat` from 1 to 1000, `delay` and `hold` up to 60000 ms (`entity/remote.rs:186-228`).
- `check_timing` of the button and page check accepts `repeat` of at least 1 and any `delay`
  and `hold` (`entity/ui.rs:690-705`).
- `voice::decode` builds the announced format with the channels as sent, 0 when unset
  (`protocol/voice.rs:95-99`); `VoiceStart::audio` takes `channels` as given
  (`protocol/voice.rs:37-51`).

## Goals / Non-Goals

**Goals:** the four points above.

**Non-Goals:** `stop_send` (not in the API docs yet, upstream first); the `temperature` of
`hvac_mode` (only in an example, upstream); a lenient `duration` of number commands.

## Decisions

- **A `Conflict` variant, not a generic status.** The API names 409 for one case; a variant
  keeps handlers from inventing codes.
- **`delay: Option<Duration>`, `hold: Duration`.** The API gives the delay to the driver and
  the hold time a default of 0.
- **One set of limits, owned by the parser.** `ui.rs` imports `MAX_REPEAT` and `MAX_MILLIS`
  from `remote.rs`. `repeat: 0` is accepted because a Remote's editor offers it; it reaches the
  handler as 1, so a press always sends.
- **0 channels is the default.** In the binary frame it is what an unset field looks like; in
  `voice_start` it cannot be meant.

## Failure-Mode Analysis

| Failure | Behaviour |
|---|---|
| A Remote sends `repeat: 0` | The handler sends once. |
| A Remote sends no `delay` | The handler gets `None` and uses its own pause. |
| A page has a command with `repeat: 1001` | Adding the entity fails, as the command would at each press. |
| A Remote leaves `channels` unset | The session goes on with one channel. |

## Risks / Trade-offs

- [Handlers that read `delay` no longer compile] → Before the first release; `unwrap_or` gives
  the old behaviour.

## Migration Plan

Handlers that matched on `delay: Duration` use `delay.unwrap_or(their_default)`.

## Open Questions

None.
