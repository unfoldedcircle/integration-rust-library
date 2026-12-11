# Tasks

Groups 1 to 3 touch disjoint files and depend only on group 1.1. Group 4 depends on 2 and 3,
group 5 on 4, group 6 on 5, group 7 on 5 and 6.

## 1. Dependencies and public value types

- [x] 1.1 Add the dependencies of the proposal to both crates' `Cargo.toml`; verify `cargo check` and `cargo +1.88.0 check --lib` pass
- [x] 1.2 `src/error.rs`: `Error`, non-exhaustive, with rustdoc; verify the display texts in a unit test
- [x] 1.3 `src/text.rs`: `Text` (language code → text, English from `&str`/`String`), with rustdoc and unit tests for construction and JSON form
- [x] 1.4 `src/metadata.rs`: `DriverMetadata`, `Developer` with `new`, `from_json`, setters and getters, rustdoc with a doctest; unit tests: complete `driver.json`, each missing required field is named, unknown keys are kept, `port` is not serialized
- [x] 1.5 `src/state.rs`: `DeviceState`, `MessageTracing` with rustdoc; unit test for the conversion to the wire value

## 2. Protocol (no I/O)

- [x] 2.1 `src/protocol/mod.rs`: `Incoming`, `ParseError`, `parse(&str)`; unit tests: request, response, event, not JSON, missing `kind`, unknown `kind`, request without `id` or `msg`, response without `req_id`, `id` reported when readable
- [x] 2.2 `src/protocol/outgoing.rs`: builders for `authentication`, `auth_required`, `result` (ok and error), `driver_version`, `driver_metadata`, `device_state`, and the three requests to the Remote; unit tests compare the JSON with the examples of the AsyncAPI specification
- [x] 2.3 `src/protocol/trace.rs`: redaction of a JSON value (secret keys, `setup_data`, `input_values`, long strings); unit tests for each rule and for nested values

## 3. Engine core (no I/O)

- [x] 3.1 `src/engine/core.rs`: `Core`, `Input`, `Effect`, sessions with authentication state, standby flag, malformed-message count, request ids and pending requests to the Remote; `src/auth.rs`: constant-time token comparison with a unit test
- [x] 3.2 Unit tests, input → effects: no token; header-authenticated; message authentication with the right and the wrong token; request before authentication; authentication timeout; `get_driver_version`; `get_driver_metadata`; `get_device_state`; `connect`; unknown request → 501; malformed → 400 and close after 10 in a row, reset by a valid message; unknown event and unknown response ignored; device state broadcast, not repeated for the same state, withheld in standby and sent on `exit_standby`; the three requests after authentication and their answers stored; disconnect removes the session

## 4. Transport and engine task

- [x] 4.1 `src/transport.rs`: listener loop, handshake with the header check and timeout, the connection `select!` loop (socket, outbound queue, heartbeat, cancel, shutdown), message size limit, write timeout, message tracing calls, the `conn` span, the close handshake
- [x] 4.2 `src/engine/mod.rs`: the engine task that feeds `Core` and applies effects (`try_send`, close on a full queue, authentication timer); unit test: a full outbound queue cancels only that connection
- [x] 4.3 `src/integration.rs`: `Integration`, `IntegrationBuilder`, `IntegrationHandle`, `bind`, `run`, `run_until` with the grace period; rustdoc with a compiled example; re-exports and the crate documentation in `src/lib.rs`

## 5. Remote simulator

- [x] 5.1 `crates/ucr-integration-testing/src/lib.rs`: `RemoteSimulator` and its builder (header token, automatic answers on or off, timeout), `request`, `send_request`, `send_event`, `send_text`, `expect_event`, `next_message`, `expect_silence`, `expect_close`, `close`; rustdoc with an example; verify with a test against a minimal WebSocket echo of the driver role inside the crate's tests

## 6. End-to-end tests

- [x] 6.1 `crates/ucr-integration/tests/server.rs`: two Remotes; address in use; idle timeout and a quiet Remote that answers pings (short intervals); oversized message; shutdown close code 1001 and `run_until` returning `Ok`
- [x] 6.2 `crates/ucr-integration/tests/authentication.rs`: every scenario of the `remote-authentication` capability, including HTTP 401 for a wrong header token
- [x] 6.3 `crates/ucr-integration/tests/messages.rs`: every scenario of `message-handling` and `driver-information` that needs a socket (ordering of answers, broadcast to two Remotes, standby)
- [x] 6.4 `crates/ucr-integration/tests/tracing.rs`: every scenario of `message-tracing`, with a capturing `tracing` subscriber

## 7. Documentation and gates

- [x] 7.1 `CHANGELOG.md`: entries under `## Unreleased` / `### Added`; `README.md`: what the library is, the minimal example, the state of the project
- [x] 7.2 `crates/ucr-integration/examples/minimal.rs`: a driver that binds, sets the device state and runs until Ctrl-C; verify it compiles in `cargo clippy --all-targets`
- [x] 7.3 Run the verification lines of `openspec/config.yaml` and `openspec validate ws-server-core --strict`; all pass

## Workflow follow-up

- Archive the change after its pull request has merged to `main`.
