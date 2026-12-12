## 1. Text messages

- [x] 1.1 `protocol/mod.rs`: read text messages into a local struct; unit test with an unknown `cat`
- [x] 1.2 `protocol/entity.rs`, `engine/core.rs`: local `SetupUserData`; `entity_ids: null` is no ids; unit tests

## 2. Binary messages

- [x] 2.1 `protocol/voice.rs`, `transport.rs`, `engine/core.rs`: ignore unknown protobuf messages, count non-protobuf frames without answering; unit and end-to-end tests

## 3. Changelog

- [x] 3.1 `CHANGELOG.md`
