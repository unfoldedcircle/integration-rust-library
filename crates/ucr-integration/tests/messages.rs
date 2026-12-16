//! Capabilities `message-handling` and `driver-information`.

mod common;

use std::time::Duration;

use common::Driver;
use serde_json::json;
use ucr_integration::{DeviceState, INTEGRATION_API_VERSION};
use ucr_integration_testing::RemoteSimulator;

const SILENCE: Duration = Duration::from_millis(100);

async fn connected() -> (Driver, RemoteSimulator) {
    let driver = Driver::start().await;
    let remote = RemoteSimulator::connect(driver.addr).await.unwrap();
    (driver, remote)
}

#[tokio::test]
async fn requests_are_answered_in_order_with_their_id() {
    let (_driver, mut remote) = connected().await;

    let mut ids = Vec::new();
    for msg in ["get_driver_version", "make_coffee", "get_driver_metadata"] {
        ids.push(remote.send_request(msg, None).await.unwrap());
    }
    for (id, msg) in ids
        .into_iter()
        .zip(["driver_version", "result", "driver_metadata"])
    {
        let response = remote.next_message().await.unwrap();
        assert_eq!(response["kind"], "resp");
        assert_eq!(response["req_id"], id);
        assert_eq!(response["msg"], msg);
    }
}

#[tokio::test]
async fn an_unknown_request_gets_501() {
    let (_driver, mut remote) = connected().await;

    let response = remote.request("make_coffee", None).await.unwrap();
    assert_eq!(response["msg"], "result");
    assert_eq!(response["code"], 501);
    assert_eq!(response["msg_data"]["code"], "NOT_IMPLEMENTED");

    let response = remote.request("get_driver_version", None).await.unwrap();
    assert_eq!(response["code"], 200);
}

#[tokio::test]
async fn malformed_messages_get_400() {
    let (_driver, mut remote) = connected().await;

    remote.send_text("not json").await.unwrap();
    let response = remote.next_message().await.unwrap();
    assert_eq!(response["msg"], "result");
    assert_eq!(response["code"], 400);
    assert_eq!(response["req_id"], 0);
    assert_eq!(response["msg_data"]["code"], "BAD_REQUEST");

    remote.send_text(r#"{"kind":"req","id":5}"#).await.unwrap();
    let response = remote.next_message().await.unwrap();
    assert_eq!(response["code"], 400);
    assert_eq!(response["req_id"], 5);
}

#[tokio::test]
async fn ten_malformed_messages_in_a_row_end_the_connection() {
    let (_driver, mut remote) = connected().await;

    for _ in 0..9 {
        remote.send_text("garbage").await.unwrap();
        assert_eq!(remote.next_message().await.unwrap()["code"], 400);
    }
    // A well-formed message in between starts the count again.
    remote.request("get_driver_version", None).await.unwrap();
    for _ in 0..10 {
        remote.send_text("garbage").await.unwrap();
        assert_eq!(remote.next_message().await.unwrap()["code"], 400);
    }
    assert_eq!(remote.expect_close().await, Ok(Some(1008)));
}

#[tokio::test]
async fn unknown_events_and_responses_are_ignored() {
    let (_driver, mut remote) = connected().await;

    remote
        .send_event("something_new", Some(json!({ "a": 1 })))
        .await
        .unwrap();
    remote
        .send_text(r#"{"kind":"resp","req_id":4711,"msg":"something","code":200}"#)
        .await
        .unwrap();
    remote.expect_silence(SILENCE).await.unwrap();

    let response = remote.request("get_driver_version", None).await.unwrap();
    assert_eq!(response["code"], 200);
}

#[tokio::test]
async fn the_driver_reports_its_metadata_and_versions() {
    let (_driver, mut remote) = connected().await;

    let response = remote.request("get_driver_metadata", None).await.unwrap();
    assert_eq!(response["msg"], "driver_metadata");
    let mut metadata = response["msg_data"].clone();
    // The intro page of the test driver, as it is given.
    let intro = metadata
        .as_object_mut()
        .unwrap()
        .remove("setup_data_schema")
        .unwrap();
    assert_eq!(intro["settings"][1]["id"], "uc.expert");
    assert_eq!(
        metadata,
        json!({
            "driver_id": "test-driver",
            "name": { "en": "Test driver" },
            "version": "1.2.3",
            "features": [{ "name": "auth.external_tokens" }]
        })
    );

    let response = remote.request("get_driver_version", None).await.unwrap();
    assert_eq!(response["msg"], "driver_version");
    assert_eq!(
        response["msg_data"],
        json!({
            "name": "Test driver",
            "version": { "api": INTEGRATION_API_VERSION, "driver": "1.2.3" }
        })
    );
}

#[tokio::test]
async fn the_device_state_is_reported_on_request_and_on_connect() {
    let (driver, mut remote) = connected().await;

    remote.send_request("get_device_state", None).await.unwrap();
    let event = remote.expect_event("device_state").await.unwrap();
    // A driver that runs is connected until it says otherwise.
    assert_eq!(event["msg_data"]["state"], "CONNECTED");
    assert_eq!(event["cat"], "DEVICE");

    driver
        .handle
        .set_device_state(DeviceState::Error)
        .await
        .unwrap();
    // The broadcast of the change.
    let event = remote.expect_event("device_state").await.unwrap();
    assert_eq!(event["msg_data"]["state"], "ERROR");

    remote.send_event("connect", None).await.unwrap();
    let event = remote.expect_event("device_state").await.unwrap();
    assert_eq!(event["msg_data"]["state"], "ERROR");
    remote.expect_silence(SILENCE).await.unwrap();
}

#[tokio::test]
async fn a_device_state_change_is_broadcast_once() {
    let driver = Driver::start().await;
    let mut first = RemoteSimulator::connect(driver.addr).await.unwrap();
    let mut second = RemoteSimulator::connect(driver.addr).await.unwrap();

    driver
        .handle
        .set_device_state(DeviceState::Error)
        .await
        .unwrap();
    for remote in [&mut first, &mut second] {
        let event = remote.expect_event("device_state").await.unwrap();
        assert_eq!(event["msg_data"]["state"], "ERROR");
    }

    driver
        .handle
        .set_device_state(DeviceState::Error)
        .await
        .unwrap();
    first.expect_silence(SILENCE).await.unwrap();
    second.expect_silence(SILENCE).await.unwrap();
}

#[tokio::test]
async fn a_remote_in_standby_receives_no_events() {
    let driver = Driver::start().await;
    let mut sleeping = RemoteSimulator::connect(driver.addr).await.unwrap();
    let mut awake = RemoteSimulator::connect(driver.addr).await.unwrap();

    common::enter_standby(&mut sleeping).await;

    driver
        .handle
        .set_device_state(DeviceState::Error)
        .await
        .unwrap();
    awake.expect_event("device_state").await.unwrap();
    sleeping.expect_silence(SILENCE).await.unwrap();

    sleeping.send_event("exit_standby", None).await.unwrap();
    let event = sleeping.expect_event("device_state").await.unwrap();
    assert_eq!(event["msg_data"]["state"], "ERROR");
    sleeping.expect_silence(SILENCE).await.unwrap();
}

#[tokio::test]
async fn the_driver_asks_the_remote_what_it_supports() {
    let driver = Driver::start().await;
    let mut remote = RemoteSimulator::builder(driver.addr)
        .manual_answers()
        .connect()
        .await
        .unwrap();

    for msg in [
        "get_version",
        "get_supported_entity_types",
        "get_localization_cfg",
    ] {
        let request = remote.next_message().await.unwrap();
        assert_eq!(request["kind"], "req");
        assert_eq!(request["msg"], msg);
    }

    // A Remote that does not answer is served all the same.
    let response = remote.request("get_driver_version", None).await.unwrap();
    assert_eq!(response["code"], 200);
}
