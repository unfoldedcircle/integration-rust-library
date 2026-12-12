# Design

## Context

Current State Analysis, measured at commit `560b774` (`main`), paths relative to
`crates/ucr-integration/src/`:

- `protocol::parse` deserializes `uc_api::ws::WsMessage` (`protocol/mod.rs:40-44`); its `cat`
  is `Option<EventCategory>`, a closed enum, so an unknown value fails the whole message.
- `set_driver_user_data` is read as `uc_api::intg::IntegrationSetup`
  (`engine/core.rs`, `fn setup_request`), an externally tagged enum: an extra key fails.
- `voice::decode` returns `None` both for a frame that is not protobuf and for one without a
  known message (`protocol/voice.rs:78`); the transport turns both into `Input::Invalid`
  (`transport.rs:230-234`), which the core answers with a 400 `result` and counts.
- `EntityIds` has `#[serde(default)] entity_ids: Vec<String>` (`protocol/entity.rs:55-59`):
  missing works, `null` fails.

## Goals / Non-Goals

**Goals:** a Remote that adds fields, categories or binary messages keeps working with this
library.

**Non-Goals:** the upstream fixes in `uc_api`; 31-3 and 31-4.

## Decisions

- **Local types for what is read, as ADR 0003 allows** while `uc_api` is strict. Only the fields
  the library uses; serde ignores the rest.
- **Two kinds of bad binary frames.** `decode` returns `Ok(None)` for a valid protobuf frame
  without a known message (ignored) and `Err(NotProtobuf)` for anything else
  (`Input::InvalidBinary`: counted, not answered, since a binary frame has no id).
- **`null` ids are no ids**, as a missing field is.

## Failure-Mode Analysis

| Failure | Behaviour |
|---|---|
| A newer Remote sends a new `cat` | The event is handled. |
| A newer Remote adds a field to its setup answer | The flow receives the values. |
| A newer Remote sends a new binary message | Ignored, with a debug log; not malformed. |
| A client sends binary garbage | Counted as malformed, not answered; ten close the connection. |

## Risks / Trade-offs

- [A message with a broken `cat` is no longer reported as malformed] → The library does not use
  `cat`; the API has it as an open string.

## Migration Plan

None.

## Open Questions

None.
