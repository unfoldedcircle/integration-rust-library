//! Capability `remote-authentication`.

mod common;

use std::time::Duration;

use common::{Driver, TOKEN};
use serde_json::json;
use ucr_integration_testing::{RemoteSimulator, SimulatorError};

async fn driver_with_token() -> Driver {
    Driver::start_with(|builder| builder.auth_token(TOKEN)).await
}

#[tokio::test]
async fn without_a_token_the_first_message_is_authentication() {
    let driver = Driver::start().await;
    let mut remote = RemoteSimulator::builder(driver.addr)
        .manual_authentication()
        .connect()
        .await
        .unwrap();

    let first = remote.next_message().await.unwrap();
    assert_eq!(first["msg"], "authentication");
    assert_eq!(first["code"], 200);
    assert_eq!(first["req_id"], 0);
    assert_eq!(first["msg_data"]["name"], "test-driver");
    assert_eq!(first["msg_data"]["version"]["driver"], "1.2.3");
}

#[tokio::test]
async fn the_right_header_token_is_accepted() {
    let driver = driver_with_token().await;
    let mut remote = RemoteSimulator::builder(driver.addr)
        .header_token(TOKEN)
        .manual_authentication()
        .connect()
        .await
        .unwrap();

    let first = remote.next_message().await.unwrap();
    assert_eq!(first["msg"], "authentication");
    assert_eq!(first["code"], 200);
    let response = remote.request("get_driver_metadata", None).await.unwrap();
    assert_eq!(response["code"], 200);
}

#[tokio::test]
async fn a_wrong_header_token_is_rejected_with_http_401() {
    let driver = driver_with_token().await;
    let result = RemoteSimulator::builder(driver.addr)
        .header_token("wrong")
        .connect()
        .await;
    assert_eq!(result.err(), Some(SimulatorError::Rejected(401)));
}

#[tokio::test]
async fn the_right_message_token_is_accepted() {
    let driver = driver_with_token().await;
    let mut remote = RemoteSimulator::builder(driver.addr)
        .manual_authentication()
        .connect()
        .await
        .unwrap();

    let first = remote.next_message().await.unwrap();
    assert_eq!(first["msg"], "auth_required");
    assert_eq!(first["msg_data"]["version"]["driver"], "1.2.3");

    let response = remote
        .request("auth", Some(json!({ "token": TOKEN })))
        .await
        .unwrap();
    assert_eq!(response["msg"], "authentication");
    assert_eq!(response["code"], 200);
    assert_eq!(response["req_id"], 1);

    let response = remote.request("get_driver_metadata", None).await.unwrap();
    assert_eq!(response["code"], 200);
}

#[tokio::test]
async fn a_wrong_message_token_ends_the_connection() {
    let driver = driver_with_token().await;
    let mut remote = RemoteSimulator::builder(driver.addr)
        .manual_authentication()
        .connect()
        .await
        .unwrap();

    let response = remote
        .request("auth", Some(json!({ "token": "wrong" })))
        .await
        .unwrap();
    assert_eq!(response["msg"], "authentication");
    assert_eq!(response["code"], 401);
    assert_eq!(remote.expect_close().await, Ok(Some(1008)));
}

#[tokio::test]
async fn an_unauthenticated_remote_is_not_served() {
    let driver = driver_with_token().await;
    let mut remote = RemoteSimulator::builder(driver.addr)
        .manual_authentication()
        .connect()
        .await
        .unwrap();
    assert_eq!(remote.next_message().await.unwrap()["msg"], "auth_required");

    let response = remote.request("get_driver_metadata", None).await.unwrap();
    assert_eq!(response["msg"], "result");
    assert_eq!(response["code"], 401);

    // No events either: neither for its own events nor for a state change.
    remote.send_event("connect", None).await.unwrap();
    driver
        .handle
        .set_device_state(ucr_integration::DeviceState::Connected)
        .await
        .unwrap();
    remote
        .expect_silence(Duration::from_millis(100))
        .await
        .unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_remote_that_never_authenticates_is_disconnected() {
    // Connect in real time: with a paused clock the timeouts of the handshake could fire.
    tokio::time::resume();
    let driver = driver_with_token().await;
    let mut remote = RemoteSimulator::builder(driver.addr)
        .manual_authentication()
        .connect()
        .await
        .unwrap();
    assert_eq!(remote.next_message().await.unwrap()["msg"], "auth_required");

    // Let the 10 seconds a Remote has to authenticate pass.
    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(11)).await;
    tokio::time::resume();

    assert_eq!(remote.expect_close().await, Ok(Some(1008)));
}
