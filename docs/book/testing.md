# Testing a driver

A driver is tested without a Remote and without a device. There are four ways:

- **Plain functions** are tested as they are. The declared settings pages of a setup are such functions.
- **A command handler** runs with a test handle of its entity, which keeps the updates the handler reports.
- **The pages of a setup** are answered by a `SetupScript`, so the driver's `discover`, `pair` and actions run in a unit
  test.
- **The whole driver** runs against `RemoteSimulator` of the crate `ucr-integration-testing`, which plays the Remote.

## Declared settings pages

`settings_form` and `apply_settings` of a `DeviceSetup` are plain functions, so they are tested without a Remote.
`SettingsContext::new(is_new, expert)` makes the context of a page, and `InputValues` can be collected from pairs of
field id and value. The tests of
[`setup_receiver`](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/crates/ucr-integration/examples/setup_receiver.rs)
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

## A command handler and an entity definition

With the feature `testing` ([how to enable it](#the-drivers-part-of-a-setup-setupscript)), `EntityHandle::for_test(id)` returns a handle of no running driver and the
updates reported with it. A command handler runs with it as a plain function. `CommandError::status` is the status code
the Remote would get:

```rust
let (lamp, mut updates) = EntityHandle::<Switch>::for_test("switch.lamp");
switch(lamp.clone(), SwitchCommand::On).await.unwrap();
assert_eq!(updates.next().unwrap()["state"], "ON");

let error = switch(lamp, SwitchCommand::Toggle).await.unwrap_err();
assert_eq!(error.status(), 501);
```

`next()` returns the attributes of the next update by their names in the Integration API, or `None`. The other calls
of a test handle, such as `redefine`, fail with `Error::Stopped`.

`Entity::definition()` returns the definition as a Remote receives it in `available_entities`, with the features,
the options and the simple commands. It needs no feature, so a test checks what the driver builds:

```rust
let lamp = Switch::entity("switch.desk", "Desk lamp").with_features([SwitchFeature::Toggle]);
assert_eq!(lamp.definition()["features"], json!(["toggle"]));
```

## The driver's part of a setup: `SetupScript`

`SetupScript` answers the pages the driver shows from a script, in order, and records them. It needs the feature
`testing` of the library, in the development dependencies only:

```toml
[dev-dependencies]
ucr-integration = { git = "https://github.com/unfoldedcircle/integration-rust-sdk", features = ["testing"] }
```

Each answer names its page by the page's id (`Form::id`) or, for a page without an id, by its English title. A page the
script doesn't expect, or one after the last answer, panics with what the driver showed, so the test fails there. The
script gives the driver what the standard flow would:

| Method | For |
| --- | --- |
| `search(values)` | the `Search` of `DeviceSetup::discover` on the normal path, with the values of the pre-search page and no address |
| `address_search(address, values)` | the `Search` of the address page of the advanced setup, with the address the user entered |
| `ui()` | the `SetupUi` of `DeviceSetup::pair` and `DeviceSetup::action` |
| `context()` | the `SetupContext` of a `SetupFlow` of its own |

From the tests of the library, a pairing with a wrong PIN, and an action that shows a confirmation:

```rust
#[tokio::test]
async fn pairing_asks_again_after_a_wrong_pin() {
    let tvs = TvSetup::default();

    // `discover` with the address the user entered on the address page.
    let script = SetupScript::new();
    let search = script.address_search("10.0.0.3", Default::default());
    let found = tvs.discover(&search).await.unwrap();
    assert_eq!(found.len(), 1);

    // `pair`: a wrong PIN, then the right one.
    let script = SetupScript::new()
        .answer("Pairing", [("pin", "0000")])
        .answer("Pairing", [("pin", "1234")]);
    let mut ui = script.ui();
    assert_eq!(tvs.pair(&mut ui, tv("3")).await.unwrap(), tv("3"));
    let shown = script.shown();
    assert_eq!(shown.len(), 2);
    assert_eq!(shown[1].error(), Some("Wrong PIN"));
    assert!(script.is_done());

    // `action`: a confirmation.
    let script = SetupScript::new().confirm("Information");
    assert_eq!(tvs.action(&mut script.ui(), "info", None).await.unwrap(), None);
}
```

The answers:

| Method | The page |
| --- | --- |
| `answer(page, values)` | answers a form with these values, by field id |
| `confirm(page)`, `decline(page)` | continues on a confirmation page, or declines it: the question fails as aborted |
| `wait(page)` | lets a page of `wait_for` wait until its work is done |
| `abort(page)` | aborts the setup on the page: the question fails as aborted, and the abort signal fires |

And what the setup is: `reconfigure()`, `intro(values)` (the values of the intro page), `answers(values)` (the values entered before a
conversation, `SetupUi::answers`), `language("de")`, `expert()` for the advanced setup, and `texts(catalog)` for
`SetupUi::text`. `shown()` returns the pages shown so far, each with its `id`, `title`, `error`, `is_confirmation` and
`fields`.

Discovery finds nothing in a script, and `SetupContext::integration` is a handle to no running driver: its calls fail.
For those, run the driver against the simulated Remote.

## The simulated Remote

`RemoteSimulator` connects to the driver over WebSocket, sends requests and events, and returns what the driver sends.
Messages are `serde_json::Value`s in the form they have on the wire, so a test checks exactly what a Remote would get.

Add it as a development dependency, next to the library:

```toml
[dependencies]
ucr-integration = { git = "https://github.com/unfoldedcircle/integration-rust-sdk" }

[dev-dependencies]
ucr-integration-testing = { git = "https://github.com/unfoldedcircle/integration-rust-sdk" }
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

`start_setup(reconfigure, intro)` starts a setup as the Remote does after its intro page, and returns a session
that answers the pages. The driver's page ids are not sent to the Remote, so the session knows a page by its English
title. From
[`tests/setup.rs`](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/crates/ucr-integration/tests/setup.rs):

```rust
let mut setup = remote
    .start_setup(false, json!({ "address": "10.0.0.5" }))
    .await
    .unwrap();
let page = setup.expect_page("Pairing").await.unwrap();
assert_eq!(page.field_ids(), ["pin"]);
setup.answer(json!({ "pin": "1" })).await.unwrap();

// A wrong PIN: the same page again, with the error.
let again = setup.expect_page("Pairing").await.unwrap();
assert_eq!(again.error(), Some("INVALID_INPUT"));
assert_eq!(again.error_message(), Some("Wrong PIN"));
setup.answer(json!({ "pin": "1234" })).await.unwrap();
assert_eq!(setup.expect_result().await.unwrap(), SetupResult::Completed);
```

| Call | What it does |
| --- | --- |
| `next()` | the next page or the result, as `SetupStep::Page` or `SetupStep::Done`; progress reports are passed over |
| `expect_page(title)` | the next page, which has to have this title |
| `expect_result()` | the result: `SetupResult::Completed`, or `Failed` with the error, such as `NOT_FOUND` |
| `answer(values)`, `confirm()`, `decline()` | answers the page |
| `abort()` | aborts the setup, as the user does on the Remote |

A `SetupPage` has the `title`, `field_ids`, `field(id)` as on the wire, `items(id)` of a dropdown, `is_confirmation`,
and the `error` and `error_message` it was shown again with.

[Testing a flow](setup/reference.md#testing-a-flow) lists the messages of a setup, for a test that sends them itself.
[`tests/device_setup.rs`](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/crates/ucr-integration/tests/device_setup.rs)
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

The [README of the crate](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/crates/ucr-integration-testing/README.md)
has a whole first test. The tests of the library use the simulator for every part of the API: see
[crates/ucr-integration/tests](https://github.com/unfoldedcircle/integration-rust-sdk/tree/main/crates/ucr-integration/tests),
for example `setup.rs` for a setup flow, `voice.rs` for a voice session and `entities.rs` for subscriptions and
updates.
