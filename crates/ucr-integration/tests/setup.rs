//! Capability `driver-setup`.

mod common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::Driver;
use serde_json::{Value, json};
use tokio::sync::Notify;
use ucr_integration::entity::{CommandError, EntityHandle, Switch, SwitchCommand};
use ucr_integration::setup::{Confirmation, Field, Form, SetupContext, SetupError};
use ucr_integration_testing::{RemoteSimulator, SetupResult, SetupStep};

const PIN: u16 = 4711;

fn pin_form() -> Form {
    Form::new("Pairing").field(Field::number("pin", "PIN", 0))
}

/// A setup that reads the address of the first page, asks for a PIN until it is right and then
/// for a confirmation. Some addresses make it fail in a particular way.
async fn flow(mut ctx: SetupContext, seen: Seen) -> Result<(), SetupError> {
    let address = ctx.values().text("address")?.to_owned();
    *seen.lock().unwrap() = Some(json!({
        "reconfigure": ctx.reconfigure(),
        "language": ctx.language(),
        "address": address,
    }));
    match address.as_str() {
        "unknown" => return Err(SetupError::not_found("No hub found")),
        "configured" => return Err(SetupError::already_configured()),
        "panic" => panic!("the flow panics"),
        _ => {}
    }

    let mut input = ctx.ask(pin_form()).await?;
    while input.parse::<u16>("pin")? != PIN {
        input = ctx.ask_again(pin_form(), "Wrong PIN").await?;
    }
    ctx.confirm(Confirmation::new("Press the button").message("On the back."))
        .await
}

/// What the flow saw of its request.
type Seen = Arc<Mutex<Option<Value>>>;

async fn driver() -> (Driver, Seen) {
    let seen = Seen::default();
    let for_flow = seen.clone();
    let driver = Driver::start_with(|b| b.setup(move |ctx| flow(ctx, for_flow.clone()))).await;
    (driver, seen)
}

async fn start(remote: &mut RemoteSimulator, address: &str) {
    let data = json!({ "setup_data": { "address": address } });
    let response = remote.request("setup_driver", Some(data)).await.unwrap();
    assert_eq!(
        (&response["msg"], &response["code"]),
        (&json!("result"), &json!(200))
    );
    let progress = setup_event(remote).await;
    assert_eq!(progress, json!({ "event_type": "SETUP", "state": "SETUP" }));
}

/// The data of the next `driver_setup_change` event.
async fn setup_event(remote: &mut RemoteSimulator) -> Value {
    let event = remote.expect_event("driver_setup_change").await.unwrap();
    assert_eq!(event["cat"], "DEVICE");
    event["msg_data"].clone()
}

async fn answer(remote: &mut RemoteSimulator, data: Value) -> Value {
    remote
        .request("set_driver_user_data", Some(data))
        .await
        .unwrap()
}

#[tokio::test]
async fn a_driver_without_a_flow_is_set_up_at_once() {
    let driver = Driver::start().await;
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();

    let data = json!({ "setup_data": {} });
    let response = remote.request("setup_driver", Some(data)).await.unwrap();
    assert_eq!(response["code"], 200);
    assert_eq!(
        setup_event(&mut remote).await,
        json!({ "event_type": "STOP", "state": "OK" })
    );
}

#[tokio::test]
async fn a_setup_from_the_first_page_to_the_end() {
    let (driver, seen) = driver().await;
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();

    let data =
        json!({ "reconfigure": true, "setup_data": { "address": "10.0.0.5" }, "language": "de" });
    let response = remote.request("setup_driver", Some(data)).await.unwrap();
    assert_eq!(response["code"], 200);
    assert_eq!(setup_event(&mut remote).await["state"], "SETUP");

    // The flow asks for the PIN.
    let page = setup_event(&mut remote).await;
    assert_eq!(page["event_type"], "SETUP");
    assert_eq!(page["state"], "WAIT_USER_ACTION");
    assert_eq!(
        page["require_user_action"]["input"],
        json!({
            "title": { "en": "Pairing" },
            "settings": [{ "id": "pin", "label": { "en": "PIN" }, "field": { "number": { "value": 0 } } }]
        })
    );
    assert_eq!(
        *seen.lock().unwrap(),
        Some(json!({ "reconfigure": true, "language": "de", "address": "10.0.0.5" }))
    );

    // A wrong PIN: the page again, with the message.
    let response = answer(&mut remote, json!({ "input_values": { "pin": "1" } })).await;
    assert_eq!(response["code"], 200);
    let page = setup_event(&mut remote).await;
    assert_eq!(page["state"], "WAIT_USER_ACTION");
    assert_eq!(page["error"], "INVALID_INPUT");
    assert_eq!(page["error_message"], json!({ "en": "Wrong PIN" }));
    assert_eq!(
        page["require_user_action"]["input"]["settings"][0]["id"],
        "pin"
    );

    // The right PIN: the confirmation.
    answer(
        &mut remote,
        json!({ "input_values": { "pin": PIN.to_string() } }),
    )
    .await;
    let page = setup_event(&mut remote).await;
    assert_eq!(
        page["require_user_action"]["confirmation"],
        json!({ "title": { "en": "Press the button" }, "message1": { "en": "On the back." } })
    );
    let response = answer(&mut remote, json!({ "confirm": true })).await;
    assert_eq!(response["code"], 200);

    assert_eq!(
        setup_event(&mut remote).await,
        json!({ "event_type": "STOP", "state": "OK" })
    );
}

#[tokio::test]
async fn the_setup_session_of_the_simulator_runs_a_setup() {
    let (driver, _) = driver().await;
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();

    let mut setup = remote
        .start_setup(false, json!({ "address": "10.0.0.5" }))
        .await
        .unwrap();
    let page = setup.expect_page("Pairing").await.unwrap();
    assert!(!page.is_confirmation());
    assert_eq!(page.field_ids(), ["pin"]);
    assert_eq!(page.error(), None);
    setup.answer(json!({ "pin": "1" })).await.unwrap();
    let again = setup.expect_page("Pairing").await.unwrap();
    assert_eq!(again.error(), Some("INVALID_INPUT"));
    assert_eq!(again.error_message(), Some("Wrong PIN"));
    setup
        .answer(json!({ "pin": PIN.to_string() }))
        .await
        .unwrap();
    // Another page than the one expected.
    let error = setup.expect_page("Pairing").await.unwrap_err();
    assert!(error.to_string().contains("Press the button"), "{error}");
    // That was the confirmation: declined, the setup fails.
    setup.decline().await.unwrap();
    assert!(matches!(
        setup.next().await.unwrap(),
        SetupStep::Done(SetupResult::Failed(_))
    ));

    // A failure the flow reports.
    let mut setup = remote
        .start_setup(false, json!({ "address": "unknown" }))
        .await
        .unwrap();
    assert_eq!(
        setup.expect_result().await.unwrap(),
        SetupResult::Failed("NOT_FOUND".into())
    );

    // An abort.
    let mut setup = remote
        .start_setup(false, json!({ "address": "10.0.0.5" }))
        .await
        .unwrap();
    setup.expect_page("Pairing").await.unwrap();
    setup.abort().await.unwrap();
    let mut setup = remote
        .start_setup(false, json!({ "address": "10.0.0.5" }))
        .await
        .unwrap();
    setup.expect_page("Pairing").await.unwrap();
    setup
        .answer(json!({ "pin": PIN.to_string() }))
        .await
        .unwrap();
    assert!(
        setup
            .expect_page("Press the button")
            .await
            .unwrap()
            .is_confirmation()
    );
    setup.confirm().await.unwrap();
    assert_eq!(setup.expect_result().await.unwrap(), SetupResult::Completed);
}

#[tokio::test]
async fn an_older_remote_gets_the_message_on_the_page() {
    let (driver, seen) = driver().await;
    let mut remote = RemoteSimulator::builder(driver.addr)
        .api_version("0.18.0")
        .connect()
        .await
        .unwrap();
    // Let the driver learn the version of the Remote.
    for _ in 0..3 {
        remote.request("get_driver_version", None).await.unwrap();
    }

    start(&mut remote, "10.0.0.5").await;
    // Without a language in the request, the language of the Remote is used.
    setup_event(&mut remote).await;
    assert_eq!(seen.lock().unwrap().as_ref().unwrap()["language"], "en_US");

    answer(&mut remote, json!({ "input_values": { "pin": "1" } })).await;
    let page = setup_event(&mut remote).await;
    assert_eq!(page["state"], "WAIT_USER_ACTION");
    assert_eq!(page["error"], Value::Null);
    let settings = &page["require_user_action"]["input"]["settings"];
    assert_eq!(
        settings[0]["field"]["label"]["value"],
        json!({ "en": "Wrong PIN" })
    );
    assert_eq!(settings[1]["id"], "pin");
}

#[tokio::test]
async fn an_older_remote_gets_the_next_page_after_a_pause() {
    let (driver, _) = driver().await;
    let mut remote = RemoteSimulator::builder(driver.addr)
        .core_version("0.88.1-bt")
        .os_version("2.14.3")
        .connect()
        .await
        .unwrap();
    // Let the driver learn the versions; without them, it waits as for an older Remote.
    for _ in 0..3 {
        remote.request("get_driver_version", None).await.unwrap();
    }

    start(&mut remote, "10.0.0.5").await;
    setup_event(&mut remote).await;
    let answered = std::time::Instant::now();
    answer(&mut remote, json!({ "input_values": { "pin": "1" } })).await;
    let page = setup_event(&mut remote).await;
    assert_eq!(page["state"], "WAIT_USER_ACTION");
    assert!(answered.elapsed() >= Duration::from_millis(100));
}

#[tokio::test]
async fn an_error_of_the_flow_ends_the_setup() {
    let (driver, _) = driver().await;
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();
    // Let the driver learn the version of the Remote.
    for _ in 0..3 {
        remote.request("get_driver_version", None).await.unwrap();
    }

    start(&mut remote, "unknown").await;
    assert_eq!(
        setup_event(&mut remote).await,
        json!({
            "event_type": "STOP", "state": "ERROR", "error": "NOT_FOUND",
            "error_message": { "en": "No hub found" }
        })
    );

    start(&mut remote, "configured").await;
    assert_eq!(
        setup_event(&mut remote).await["error"],
        "ALREADY_CONFIGURED"
    );

    // A panic of the flow is an error too, and the next setup works.
    start(&mut remote, "panic").await;
    let stop = setup_event(&mut remote).await;
    assert_eq!(
        (&stop["state"], &stop["error"]),
        (&json!("ERROR"), &json!("OTHER"))
    );
    // The message of the library comes in the languages of its catalog.
    let message = &stop["error_message"];
    assert_eq!(message["en"], "The setup failed unexpectedly.");
    assert_eq!(
        message["de_DE"],
        "Die Einrichtung ist unerwartet fehlgeschlagen."
    );
    start(&mut remote, "10.0.0.5").await;
    assert_eq!(setup_event(&mut remote).await["state"], "WAIT_USER_ACTION");
}

#[tokio::test]
async fn a_declined_confirmation_ends_the_setup() {
    let (driver, _) = driver().await;
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();
    start(&mut remote, "10.0.0.5").await;
    setup_event(&mut remote).await;
    answer(
        &mut remote,
        json!({ "input_values": { "pin": PIN.to_string() } }),
    )
    .await;
    setup_event(&mut remote).await;

    answer(&mut remote, json!({ "confirm": false })).await;
    let stop = setup_event(&mut remote).await;
    assert_eq!(
        (&stop["event_type"], &stop["state"]),
        (&json!("STOP"), &json!("ERROR"))
    );
}

#[tokio::test]
async fn an_aborted_setup_ends_silently_and_another_can_start() {
    let (driver, _) = driver().await;
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();
    start(&mut remote, "10.0.0.5").await;
    setup_event(&mut remote).await;

    remote
        .send_event("abort_driver_setup", Some(json!({ "error": "NONE" })))
        .await
        .unwrap();
    remote
        .expect_silence(Duration::from_millis(150))
        .await
        .unwrap();
    // The page is gone.
    let response = answer(&mut remote, json!({ "input_values": { "pin": "1" } })).await;
    assert_eq!(response["code"], 400);

    start(&mut remote, "10.0.0.5").await;
    assert_eq!(setup_event(&mut remote).await["state"], "WAIT_USER_ACTION");
}

#[tokio::test]
async fn a_setup_ends_when_its_remote_disconnects() {
    let (driver, _) = driver().await;
    let mut first = RemoteSimulator::connect(driver.addr).await.unwrap();
    start(&mut first, "10.0.0.5").await;
    setup_event(&mut first).await;

    // While the first setup runs, another Remote cannot start one.
    let mut second = RemoteSimulator::connect(driver.addr).await.unwrap();
    let data = json!({ "setup_data": { "address": "10.0.0.5" } });
    let response = second.request("setup_driver", Some(data)).await.unwrap();
    assert_eq!(response["code"], 503);

    first.close().await;
    // The driver notices the closed connection after a moment.
    for attempt in 0.. {
        let data = json!({ "setup_data": { "address": "10.0.0.5" } });
        let response = second.request("setup_driver", Some(data)).await.unwrap();
        if response["code"] == 200 {
            break;
        }
        assert!(
            attempt < 20,
            "the setup of the closed connection is not released"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(setup_event(&mut second).await["state"], "SETUP");
    assert_eq!(setup_event(&mut second).await["state"], "WAIT_USER_ACTION");
}

#[tokio::test]
async fn user_data_without_a_question_is_rejected() {
    let (driver, _) = driver().await;
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();
    let response = answer(&mut remote, json!({ "confirm": true })).await;
    assert_eq!(response["code"], 400);
    assert_eq!(response["msg_data"]["code"], "BAD_REQUEST");

    // A confirmation where input is asked for.
    start(&mut remote, "10.0.0.5").await;
    setup_event(&mut remote).await;
    let response = answer(&mut remote, json!({ "confirm": true })).await;
    assert_eq!(response["code"], 400);
}

/// What the flows of a driver did, in order.
type Log = Arc<Mutex<Vec<String>>>;

/// A flow that shows a page and, when its setup is aborted, takes a while to let go of the
/// device before it returns.
async fn lingering_flow(mut ctx: SetupContext, log: Log) -> Result<(), SetupError> {
    let address = ctx.values().text("address")?.to_owned();
    log.lock().unwrap().push(format!("start {address}"));
    let asked = ctx.ask(pin_form()).await;
    if asked.is_err() {
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    log.lock().unwrap().push(format!("end {address}"));
    asked.map(|_| ())
}

#[tokio::test]
async fn a_setup_started_over_waits_for_the_old_flow() {
    let log = Log::default();
    let for_flow = log.clone();
    let driver =
        Driver::start_with(|b| b.setup(move |ctx| lingering_flow(ctx, for_flow.clone()))).await;
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();
    start(&mut remote, "first").await;
    assert_eq!(setup_event(&mut remote).await["state"], "WAIT_USER_ACTION");

    // Starting over aborts the first setup, whose flow needs a moment to return.
    start(&mut remote, "second").await;
    assert_eq!(setup_event(&mut remote).await["state"], "WAIT_USER_ACTION");
    assert_eq!(
        *log.lock().unwrap(),
        ["start first", "end first", "start second"]
    );
}

#[tokio::test]
async fn a_setup_ends_after_the_timeout() {
    let log = Log::default();
    let for_flow = log.clone();
    let driver = Driver::start_with(|b| {
        b.setup(move |ctx| lingering_flow(ctx, for_flow.clone()))
            .setup_timeout(Duration::from_millis(200))
    })
    .await;
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();
    start(&mut remote, "10.0.0.5").await;
    assert_eq!(setup_event(&mut remote).await["state"], "WAIT_USER_ACTION");

    assert_eq!(
        setup_event(&mut remote).await,
        json!({ "event_type": "STOP", "state": "ERROR", "error": "TIMEOUT" })
    );
    // The flow was ended as on an abort, and its result is not sent.
    remote
        .expect_silence(Duration::from_millis(500))
        .await
        .unwrap();
    assert_eq!(*log.lock().unwrap(), ["start 10.0.0.5", "end 10.0.0.5"]);
}

fn link_page() -> Confirmation {
    Confirmation::new("Link the hub").message("Press the button.")
}

/// Logs when it is dropped: the work of a page is stopped.
struct Work(Log);

impl Drop for Work {
    fn drop(&mut self) {
        self.0.lock().unwrap().push("work dropped".to_owned());
    }
}

/// A flow that links a hub. At the address `error`, the user confirms the link page and is
/// shown it again with an error. Otherwise the page waits for the button, which the test
/// presses, and the flow then confirms the link.
async fn linking_flow(
    mut ctx: SetupContext,
    button: Arc<Notify>,
    log: Log,
) -> Result<(), SetupError> {
    if ctx.values().text("address")? == "error" {
        ctx.confirm(link_page()).await?;
        return ctx
            .confirm(link_page().id("link").error("Button not pressed"))
            .await;
    }
    let work = async {
        let _work = Work(log.clone());
        button.notified().await;
        "token"
    };
    let linked = ctx.wait_for(link_page().id("link"), work).await;
    let kind = linked.as_ref().map_err(SetupError::kind);
    log.lock().unwrap().push(format!("{kind:?}"));
    linked?;
    ctx.confirm(Confirmation::new("Linked")).await
}

/// A driver with the linking flow, its button and its log, and a Remote that has reported its
/// API version.
async fn linking(api: &str) -> (Driver, RemoteSimulator, Arc<Notify>, Log) {
    let (button, log) = (Arc::new(Notify::new()), Log::default());
    let (for_flow, log_for_flow) = (button.clone(), log.clone());
    let driver = Driver::start_with(|b| {
        b.setup(move |ctx| linking_flow(ctx, for_flow.clone(), log_for_flow.clone()))
    })
    .await;
    let mut remote = RemoteSimulator::builder(driver.addr)
        .api_version(api)
        .connect()
        .await
        .unwrap();
    // Let the driver learn the version of the Remote.
    for _ in 0..3 {
        remote.request("get_driver_version", None).await.unwrap();
    }
    (driver, remote, button, log)
}

#[tokio::test]
async fn a_confirmation_is_shown_again_with_an_error() {
    let (_driver, mut remote, _, _) = linking("0.20.0").await;
    start(&mut remote, "error").await;
    let first = setup_event(&mut remote).await;
    answer(&mut remote, json!({ "confirm": true })).await;

    let page = setup_event(&mut remote).await;
    assert_eq!(page["state"], "WAIT_USER_ACTION");
    assert_eq!(page["error"], "INVALID_INPUT");
    assert_eq!(page["error_message"], json!({ "en": "Button not pressed" }));
    assert_eq!(
        page["require_user_action"], first["require_user_action"],
        "the same page"
    );
}

#[tokio::test]
async fn an_older_remote_gets_the_confirmation_error_in_the_text() {
    let (_driver, mut remote, _, _) = linking("0.18.0").await;
    start(&mut remote, "error").await;
    setup_event(&mut remote).await;
    answer(&mut remote, json!({ "confirm": true })).await;

    let page = setup_event(&mut remote).await;
    assert_eq!(page["state"], "WAIT_USER_ACTION");
    assert_eq!(page["error"], Value::Null);
    assert_eq!(page["error_message"], Value::Null);
    assert_eq!(
        page["require_user_action"]["confirmation"],
        json!({
            "title": { "en": "Link the hub" },
            "message1": { "en": "Button not pressed\n\nPress the button." }
        })
    );
}

#[tokio::test]
async fn a_waiting_page_moves_on_when_the_work_is_done() {
    let (_driver, mut remote, button, log) = linking("0.20.0").await;
    start(&mut remote, "10.0.0.5").await;
    let page = setup_event(&mut remote).await;
    assert_eq!(
        page["require_user_action"]["confirmation"]["title"],
        json!({ "en": "Link the hub" })
    );

    // The button is pressed a while later; the Remote sends nothing.
    remote
        .expect_silence(Duration::from_millis(300))
        .await
        .unwrap();
    button.notify_one();
    let page = setup_event(&mut remote).await;
    assert_eq!(
        page["require_user_action"]["confirmation"]["title"],
        json!({ "en": "Linked" })
    );
    assert_eq!(*log.lock().unwrap(), ["work dropped", r#"Ok("token")"#]);
}

#[tokio::test]
async fn a_waiting_page_confirmed_too_early_waits_for_the_work() {
    let (_driver, mut remote, button, _) = linking("0.20.0").await;
    start(&mut remote, "10.0.0.5").await;
    setup_event(&mut remote).await;

    let response = answer(&mut remote, json!({ "confirm": true })).await;
    assert_eq!(response["code"], 200);
    remote
        .expect_silence(Duration::from_millis(300))
        .await
        .unwrap();
    button.notify_one();
    let page = setup_event(&mut remote).await;
    assert_eq!(
        page["require_user_action"]["confirmation"]["title"],
        json!({ "en": "Linked" })
    );
}

#[tokio::test]
async fn an_abort_while_waiting_drops_the_work() {
    let (_driver, mut remote, _, log) = linking("0.20.0").await;
    start(&mut remote, "10.0.0.5").await;
    setup_event(&mut remote).await;
    // Even after the user confirmed the page.
    answer(&mut remote, json!({ "confirm": true })).await;

    remote
        .send_event("abort_driver_setup", Some(json!({ "error": "NONE" })))
        .await
        .unwrap();
    remote
        .expect_silence(Duration::from_millis(150))
        .await
        .unwrap();
    assert_eq!(*log.lock().unwrap(), ["work dropped", "Err(Aborted)"]);
}

#[tokio::test]
async fn a_declined_waiting_page_drops_the_work() {
    let (_driver, mut remote, _, log) = linking("0.20.0").await;
    start(&mut remote, "10.0.0.5").await;
    setup_event(&mut remote).await;

    answer(&mut remote, json!({ "confirm": false })).await;
    let stop = setup_event(&mut remote).await;
    assert_eq!(
        (&stop["event_type"], &stop["state"]),
        (&json!("STOP"), &json!("ERROR"))
    );
    assert_eq!(*log.lock().unwrap(), ["work dropped", "Err(Aborted)"]);
}

async fn ignore(_: EntityHandle<Switch>, _: SwitchCommand) -> Result<(), CommandError> {
    Ok(())
}

/// A flow that adds the entity of the device it set up.
async fn adding_flow(ctx: SetupContext) -> Result<(), SetupError> {
    let handler = ignore as fn(EntityHandle<Switch>, SwitchCommand) -> _;
    ctx.integration()
        .add_entity(Switch::entity("lamp", "Lamp"), handler)
        .await
        .map_err(|error| SetupError::other(error.to_string()))?;
    Ok(())
}

#[tokio::test]
async fn a_flow_adds_the_entities_it_set_up() {
    let driver = Driver::start_with(|b| b.setup(adding_flow)).await;
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();
    start(&mut remote, "10.0.0.5").await;
    assert_eq!(
        setup_event(&mut remote).await,
        json!({ "event_type": "STOP", "state": "OK" })
    );

    let response = remote
        .request("get_available_entities", None)
        .await
        .unwrap();
    let entities = &response["msg_data"]["available_entities"];
    assert_eq!(entities[0]["entity_id"], "lamp", "{entities}");
}

#[tokio::test]
async fn a_flow_without_an_intro_page_is_not_used() {
    // A flow that would ask a page.
    let flow = |mut ctx: SetupContext| async move {
        ctx.ask(ucr_integration::setup::Form::new("Never")).await?;
        Ok::<(), SetupError>(())
    };
    let driver = Driver::start_from(common::metadata_without_intro(), |b| b.setup(flow)).await;
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();

    // The library makes no intro page up: the Remote sets the driver up without a setup.
    let response = remote.request("get_driver_metadata", None).await.unwrap();
    let metadata = &response["msg_data"];
    assert_eq!(metadata["setup_data_schema"], Value::Null, "{metadata}");
    // A setup request completes at once, without the flow.
    let data = json!({ "setup_data": {} });
    let response = remote.request("setup_driver", Some(data)).await.unwrap();
    assert_eq!(response["code"], 200);
    assert_eq!(
        setup_event(&mut remote).await,
        json!({ "event_type": "STOP", "state": "OK" })
    );
}
