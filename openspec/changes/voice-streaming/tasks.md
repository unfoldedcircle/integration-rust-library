# Tasks

Groups 1 and 2 touch disjoint files. Group 3 depends on both, group 4 on 3.

## 1. Types (no I/O)

- [x] 1.1 `Cargo.toml` files: `prost`, `bytes`, the `prost` feature of `uc_api`; verify `cargo check` and `cargo +1.88.0 check --lib`
- [x] 1.2 `src/voice/mod.rs`: `AudioConfig`, `SampleFormat`, `VoiceProfile`, `VoiceError`, `VoiceErrorKind` with rustdoc and unit tests; `src/entity/voice_assistant.rs`: the entity kind with features, options, state and update; unit tests for the definition JSON
- [x] 1.3 `src/protocol/voice.rs`: decoding a binary frame into begin, data and end; the lenient `voice_start` parameters; `src/protocol/outgoing.rs`: `assistant_event`; unit tests with hand-encoded frames and against the event examples of the specification

## 2. Sessions in the core (no I/O)

- [x] 2.1 `src/engine/core.rs`: voice entities, sessions, `voice_start`, the frame inputs, events and the result of a handler, overflow, the effects to start, feed and abort a session
- [x] 2.2 Unit tests, input → effects: start with defaults and with parameters; missing session id (400); another command (501); a running session (503); `ready` once; audio in order and only from the session's Remote; unknown session ignored; begin with matching and with other format; end; each report; result ok, each error kind; overflow; disconnect aborts; events of an ended session ignored

## 3. Session task, engine, transport, public API

- [x] 3.1 `src/voice/session.rs`: `VoiceHandler` with the closure implementation, `VoiceSession`, the session task (panic, timeout, grace period); unit tests with a channel in place of the engine
- [x] 3.2 `src/engine/mod.rs`: voice handlers per entity, applying the voice effects; `src/transport.rs`: binary frames decoded and traced; `src/integration.rs` and `src/device.rs`: `add_voice_assistant`; re-exports; rustdoc with a compiled example

## 4. Simulator, end-to-end tests, example, documentation

- [x] 4.1 `crates/ucr-integration-testing`: `send_binary` and the three voice frames, encoded by hand; a test that the library decodes them
- [x] 4.2 `crates/ucr-integration/tests/voice.rs`: every scenario of `voice-assistant` through the simulator
- [x] 4.3 `crates/ucr-integration/examples/voice.rs`: an assistant that reports how much audio it heard; `CHANGELOG.md` entries; README list updated
- [x] 4.4 Run the verification lines of `openspec/config.yaml` and `openspec validate --changes --strict`; all pass

## Workflow follow-up

- Archive the change after its pull request has merged to `main`.
