## 1. One flow at a time

- [ ] 1.1 `src/engine/core.rs`: track the setup whose flow runs; keep the request of a setup started meanwhile and start it when that flow reports its end; drop it on abort; unit tests
- [ ] 1.2 `src/setup/mod.rs`: rustdoc of `SetupFlow` on the order of flows and the timeout; PIN as a text field with a pattern

## 2. Setup timeout

- [ ] 2.1 `src/env.rs`: `UC_SETUP_TIMEOUT`; unit tests
- [ ] 2.2 `src/integration.rs`, `src/engine/mod.rs`, `src/setup/mod.rs`: `IntegrationBuilder::setup_timeout`, default 300 s, the timer in the flow task and `Input::SetupTimedOut`; `src/engine/core.rs`: `STOP`/`ERROR` with `TIMEOUT` and the abort; unit tests
- [ ] 2.3 `tests/setup.rs`: a restarted setup waits for the old flow; a setup times out

## 3. Tracing and docs

- [ ] 3.1 `src/protocol/trace.rs`: hide text, text area and password values of a setup page; unit test
- [ ] 3.2 `examples/setup.rs`: PIN as a text field with a pattern; `CHANGELOG.md`
