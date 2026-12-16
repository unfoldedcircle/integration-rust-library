# ucr-integration-testing

A simulated Remote for testing an integration driver built with
[`ucr-integration`](../ucr-integration), without a Remote and without a device.

`RemoteSimulator` plays the Remote's side of the
[Integration API](https://github.com/unfoldedcircle/core-api/tree/main/integration-api). It connects to the
driver over WebSocket, sends requests and events, and returns what the driver sends. Messages are
`serde_json::Value`s in the form they have on the wire, for example
`{"kind": "resp", "req_id": 1, "msg": "driver_version", "code": 200, "msg_data": {…}}`, so a test checks exactly what a
Remote would get.

⚠️ Like the library, the simulator is under development, and its interface can still change.

## Setup

Add it as a development dependency, next to the library:

```toml
[dependencies]
ucr-integration = { git = "https://github.com/unfoldedcircle/integration-rust-sdk" }

[dev-dependencies]
ucr-integration-testing = { git = "https://github.com/unfoldedcircle/integration-rust-sdk" }
serde_json = "1"
tokio = { version = "1", features = ["macros", "rt"] }
```

## A first test

The test starts the driver on a free port of the loopback interface, without mDNS advertisement, so that tests can run
in parallel. Then it connects the simulator and talks to the driver as a Remote does.

```rust
use serde_json::json;
use ucr_integration::entity::{CommandError, EntityHandle, Switch, SwitchCommand, SwitchState};
use ucr_integration::{DriverMetadata, Integration};
use ucr_integration_testing::RemoteSimulator;

async fn switch(lamp: EntityHandle<Switch>, command: SwitchCommand) -> Result<(), CommandError> {
    let state = match command {
        SwitchCommand::On => SwitchState::On,
        SwitchCommand::Off => SwitchState::Off,
        _ => return Err(CommandError::NotImplemented("only on and off".into())),
    };
    lamp.update(state).await.ok();
    Ok(())
}

#[tokio::test]
async fn the_lamp_switches_on() {
    // The driver under test.
    let metadata = DriverMetadata::new("test-driver", "Test driver", "1.0.0").unwrap();
    let integration = Integration::builder(metadata)
        .listen(([127, 0, 0, 1], 0))
        .mdns(false)
        .bind()
        .await
        .unwrap();
    let addr = integration.local_addr();
    let handle = integration.handle();
    let entity = Switch::entity("switch.lamp", "Lamp").with_attributes(SwitchState::Off);
    handle.add_entity(entity, switch).await.unwrap();
    // The driver runs until the test ends.
    tokio::spawn(integration.run_until(std::future::pending()));

    // Connects, and waits until the driver has authenticated it.
    let mut remote = RemoteSimulator::connect(addr).await.unwrap();

    // What a Remote does at the start of a session: subscribe, then read the states.
    let subscribe = json!({ "entity_ids": ["switch.lamp"] });
    remote.request("subscribe_events", Some(subscribe)).await.unwrap();
    let states = remote.request("get_entity_states", None).await.unwrap();
    assert_eq!(states["msg_data"][0]["attributes"]["state"], "OFF");

    let command = json!({ "entity_id": "switch.lamp", "cmd_id": "on" });
    let response = remote.request("entity_command", Some(command)).await.unwrap();
    assert_eq!(response["code"], 200);
    let change = remote.expect_event("entity_change").await.unwrap();
    assert_eq!(change["msg_data"]["attributes"]["state"], "ON");
}
```

The address and port are set in code, so the environment variables of the Remote (`UC_INTEGRATION_INTERFACE`,
`UC_INTEGRATION_HTTP_PORT`) don't change them. Other settings are still read from the environment of the shell that runs
the tests, `UC_SETUP_TIMEOUT` for example.

## What the simulator does for you

- **Authentication.** `connect` waits for the driver's `authentication` message. With a token, set it with
  `RemoteSimulator::builder(addr).header_token(…)`. To test authentication itself, `manual_authentication()` leaves the
  first message to the test.
- **The driver's requests.** After the authentication the driver asks the Remote for its version, the entity types it
  supports and its localization. The simulator answers them while a later call waits, as a Remote with API `0.20.0`,
  core `0.88.2` and firmware `2.15.0` that supports every entity type and uses `en_US`. `api_version`, `core_version`
  and `os_version` change the versions; `manual_answers()` leaves the requests to the test.
- **Messages in between.** `request` returns the response to its request, and `expect_event` the next event with that
  name. Other messages that arrive meanwhile are kept for the following calls, so a test doesn't depend on their order.
- **Pings** are answered while a call waits.

## Things to know

- **The versions arrive with a delay.** Until the driver has the answers to its requests, it treats the Remote as one
  that reported nothing. A test that depends on what the Remote reports, such as the API version or the entity types,
  sends two requests first, for example `get_driver_version` twice.
- **The current state needs a read first.** A subscription sends the current state of its entities only after the
  Remote has read the states with `get_entity_states` in this session; until then, the response to that read carries
  them. A test that subscribes and then waits for an `entity_change` with the current state waits in vain. Changes that
  the driver reports after the subscription arrive either way.
- **Each call waits 2 seconds** by default, then fails with `SimulatorError::Timeout`. `timeout(…)` on the builder
  changes it. `expect_silence(duration)` checks that the driver sends nothing.
- **A test of a long timeout** skips the wait with Tokio's paused clock. Pause it only around the wait, with the
  `test-util` feature of `tokio` and the default single-thread runtime of `#[tokio::test]`. The crate documentation has
  an example.

## Calls

| Call | What it does |
| --- | --- |
| `request(msg, msg_data)` | sends a request and returns the response to it |
| `send_request(msg, msg_data)`, `expect_response(id)` | the same in two steps, for requests that overlap |
| `send_event(msg, msg_data)` | sends an event, such as `connect`, `enter_standby` or `abort_driver_setup` |
| `expect_event(msg)` | returns the next event with that name |
| `next_message()`, `expect(what, predicate)` | the next message, or the first one that matches |
| `expect_silence(duration)`, `expect_close()` | checks that nothing comes, or waits for the driver to close |
| `send_text(text)`, `send_binary(bytes)` | raw frames, for malformed input |
| `voice_begin`, `voice_data`, `voice_end` | the audio of a voice session, as the Remote's microphone sends it |
| `close()` | closes the connection |

## A setup

`start_setup(reconfigure, intro)` starts the setup of the driver and returns a `SetupSession`. Its `next()`
returns the next page or the result and passes over progress reports. A page is known by its English title, since the
page ids of the driver are not sent to the Remote:

```rust
// The advanced setup of the standard flow, with the address of the device.
let mut setup = remote.start_setup(false, json!({ "uc.expert": "true" })).await?;
setup.expect_page("Advanced setup").await?;
setup.answer(json!({ "uc.mode": "address" })).await?;
setup.expect_page("Address of the device").await?;
setup.answer(json!({ "uc.address": "10.0.0.5" })).await?;
let pin = setup.expect_page("Pairing").await?;
assert_eq!(pin.field_ids(), ["pin"]);
setup.answer(json!({ "pin": "1234" })).await?;
assert_eq!(setup.expect_result().await?, SetupResult::Completed);
```

| Call | What it does |
|---|---|
| `next()` | the next page (`SetupStep::Page`) or the result (`SetupStep::Done`) |
| `expect_page(title)`, `expect_result()` | the same, and checks that the page or the result comes |
| `answer(values)`, `confirm()`, `decline()` | answer a form or a confirmation page |
| `abort()` | aborts the setup, as the user does |

A `SetupPage` gives its `title()`, `field_ids()`, a `field(id)`, the `items(id)` of a dropdown, the `error()` and
`error_message()` it was shown again with, and the `raw()` event data. `SetupResult` is `Completed` or `Failed` with
the error code, such as `NOT_FOUND`.

The driver's own part of a setup, without a socket, is tested with `SetupScript` of the library itself: see the
feature `testing` of [`ucr-integration`](../ucr-integration).

The calls return `SimulatorError`: `Rejected` with the HTTP status if the driver refused the connection, `Timeout` and
`Closed` while waiting, `Connection` if a message could not be sent, `Unexpected` if something else arrived.

The tests of the library use the simulator for every part of the API: see [crates/ucr-integration/tests](../ucr-integration/tests),
for example `setup.rs` for a setup flow, `voice.rs` for a voice session and `entities.rs` for subscriptions and
updates.

## License

Licensed under either of [Apache License, Version 2.0](../../LICENSE-APACHE) or [MIT license](../../LICENSE-MIT), at
your option.
