# Testing a driver

A driver is tested without a Remote and without a device. There are two ways:

- **Plain functions** are tested as they are. The declared settings pages of a setup are such functions.
- **The whole driver** runs against `RemoteSimulator` of the crate `ucr-integration-testing`, which plays the Remote.

## Declared settings pages

`settings_form` and `apply_settings` of a `DeviceSetup` are plain functions, so they are tested without a Remote.
`SettingsContext::new(is_new, expert)` makes the context of a page, and `InputValues` can be collected from pairs of
field id and value. The tests of
[`setup_receiver`](https://github.com/unfoldedcircle/integration-rust-library/blob/main/crates/ucr-integration/examples/setup_receiver.rs)
do this:

```rust
#[test]
fn a_receiver_with_one_zone_has_no_zones_page() {
    let setup = setup();
    let office = receiver(
        "avr-office",
        "AVR 1000",
        [192, 168, 1, 52].into(),
        &["Main"],
    );
    let new = SettingsContext::new(true, false);
    assert!(setup.settings_form("zones", &office, &new).is_none());
    assert!(setup.settings_form("zones", &living_room(), &new).is_some());
}

#[tokio::test]
async fn a_startup_volume_above_the_maximum_is_rejected() {
    let input: InputValues = [
        ("volume_step", "1.5"),
        ("startup_volume", "60"),
        ("max_volume", "50"),
    ]
    .into_iter()
    .collect();
    let error = setup()
        .apply_settings("connection", living_room(), &input)
        .await
        .unwrap_err();
    assert_eq!(error.kind(), SetupErrorKind::InvalidInput);
}
```

Run them with `cargo test --example setup_receiver`.

## The simulated Remote

`RemoteSimulator` connects to the driver over WebSocket, sends requests and events, and returns what the driver sends.
Messages are `serde_json::Value`s in the form they have on the wire, so a test checks exactly what a Remote would get.

Add it as a development dependency, next to the library:

```toml
[dependencies]
ucr-integration = { git = "https://github.com/unfoldedcircle/integration-rust-library" }

[dev-dependencies]
ucr-integration-testing = { git = "https://github.com/unfoldedcircle/integration-rust-library" }
serde_json = "1"
tokio = { version = "1", features = ["macros", "rt"] }
```

### Start the driver

Start the driver on a free port of the loopback interface, without mDNS advertisement, so that tests can run in
parallel. The driver runs in a task until the test ends:

```rust
let metadata = DriverMetadata::new("test-driver", "Test driver", "1.0.0").unwrap();
let integration = Integration::builder(metadata)
    .listen(([127, 0, 0, 1], 0))
    .mdns(false)
    .bind()
    .await
    .unwrap();
let addr = integration.local_addr();
let handle = integration.handle();
// Add the entities, devices or setup flow of the driver here.
tokio::spawn(integration.run_until(std::future::pending()));
```

The address and port are set in code, so the environment variables of the Remote (`UC_INTEGRATION_INTERFACE`,
`UC_INTEGRATION_HTTP_PORT`) don't change them. Other settings are still read from the environment of the shell that runs
the tests, `UC_SETUP_TIMEOUT` for example.

### Talk to it as a Remote

`RemoteSimulator::connect` connects and waits until the driver has authenticated it. `request` sends a request and
returns the response to it; `expect_event` returns the next event with that name:

```rust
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
```

Other messages that arrive meanwhile are kept for the following calls, so a test doesn't depend on their order. The
simulator also answers the driver's requests for the version, the supported entity types and the localization of the
Remote, and answers pings.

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

`RemoteSimulator::builder(addr)` changes how the simulator connects and answers, then `connect()`:

| Option | What it does |
| --- | --- |
| `header_token(token)` | sends the token of a driver that requires one |
| `manual_authentication()` | leaves the first message, `authentication`, to the test |
| `manual_answers()` | leaves the driver's requests to the test |
| `api_version`, `core_version`, `os_version` | the versions the simulator reports |
| `timeout(duration)` | how long each call waits, 2 seconds by default; then it fails with `SimulatorError::Timeout` |

### A setup flow

A setup is a sequence of messages: `setup_driver` starts it, each page arrives as a `driver_setup_change` event, and
`set_driver_user_data` answers it. From
[`tests/setup.rs`](https://github.com/unfoldedcircle/integration-rust-library/blob/main/crates/ucr-integration/tests/setup.rs):

```rust
let data = json!({ "setup_data": { "address": "10.0.0.5" } });
let response = remote.request("setup_driver", Some(data)).await.unwrap();
assert_eq!(response["code"], 200);

// The flow asks for the PIN.
let page = remote.expect_event("driver_setup_change").await.unwrap();
// ...
let data = json!({ "input_values": { "pin": "1" } });
remote.request("set_driver_user_data", Some(data)).await.unwrap();
```

[Testing a flow](setup/reference.md#testing-a-flow) lists the messages of a setup.
[`tests/device_setup.rs`](https://github.com/unfoldedcircle/integration-rust-library/blob/main/crates/ucr-integration/tests/device_setup.rs)
tests the standard flow this way. Keep the store of the test in a directory of its own
(`DeviceStore::with(ConfigStore::at(path))`).

## Things to know

- **The versions arrive with a delay.** Until the driver has the answers to its requests, it treats the Remote as one
  that reported nothing. A test that depends on what the Remote reports, such as the API version or the entity types,
  sends two requests first, for example `get_driver_version` twice.
- **The current state needs a read first.** A subscription sends the current state of its entities only after the
  Remote has read the states with `get_entity_states` in this session.
- **A page that moves on by itself** may take longer than the simulator waits by default: set a longer `timeout`.
- **A test of a long timeout** skips the wait with Tokio's paused clock. The crate documentation of
  `ucr-integration-testing` has an example.

The [README of the crate](https://github.com/unfoldedcircle/integration-rust-library/blob/main/crates/ucr-integration-testing/README.md)
has a whole first test. The tests of the library use the simulator for every part of the API: see
[crates/ucr-integration/tests](https://github.com/unfoldedcircle/integration-rust-library/tree/main/crates/ucr-integration/tests),
for example `setup.rs` for a setup flow, `voice.rs` for a voice session and `entities.rs` for subscriptions and
updates.
