# Proposal

## Why

The driver reads some messages with the strict types of `uc_api`, so a Remote that is newer than
the library can break it (issues #24 and #31):

- Every text message is read as `uc_api`'s `WsMessage`, whose `cat` is a closed enum. An event
  with a category the library does not know fails to parse: the event is lost and counts as
  malformed, and ten of them close the connection. The API has `cat` as an open string.
- `set_driver_user_data` is read as `uc_api`'s `IntegrationSetup`, an enum that rejects any other
  key. A Remote that adds a field to its answer breaks every setup with a misleading 400.
- A binary frame that decodes as protobuf but carries a message this version does not know is
  counted as malformed and answered with a JSON `result` that has no request to belong to.
- `entity_ids: null` in `subscribe_events` is answered with 400.

## What Changes

- Text messages are read into a local struct with only the fields the library uses; `cat`, `ts`
  and any other field are ignored.
- `set_driver_user_data` is read into a local struct with `input_values` and `confirm`; other
  fields are ignored.
- A protobuf frame without a known message is ignored, with a debug log. A frame that is not
  protobuf counts as malformed and is not answered.
- `entity_ids: null` is taken as no ids.

Not in this change: a close frame after invalid UTF-8 (31-3, diagnostics only) and a limit on
connections (31-4), which could turn away a legitimate Remote.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `message-handling`: fields and binary messages of a newer Remote are tolerated.

## Impact

- Code: `protocol/mod.rs`, `protocol/entity.rs`, `protocol/voice.rs`, `transport.rs`,
  `engine/core.rs`.
- No public API change, no new crates. The `uc_api` issues for an open `cat` and a tolerant
  `IntegrationSetup` are upstream work; the local types can go when they are fixed.
