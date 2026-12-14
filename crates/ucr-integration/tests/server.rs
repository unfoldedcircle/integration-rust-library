//! Capability `websocket-server`.

mod common;

use std::time::Duration;

use common::Driver;
use ucr_integration::{DeviceState, Error, Integration};
use ucr_integration_testing::RemoteSimulator;

const PING: Duration = Duration::from_millis(50);
const IDLE: Duration = Duration::from_millis(200);

#[tokio::test]
async fn two_remotes_are_served_independently() {
    let driver = Driver::start().await;
    let first = RemoteSimulator::connect(driver.addr).await.unwrap();
    let mut second = RemoteSimulator::connect(driver.addr).await.unwrap();

    let response = second.request("get_driver_version", None).await.unwrap();
    assert_eq!(response["msg"], "driver_version");
    first.close().await;
    let response = second.request("get_driver_version", None).await.unwrap();
    assert_eq!(response["code"], 200);
}

#[tokio::test]
async fn an_address_in_use_is_reported() {
    let driver = Driver::start().await;
    let error = Integration::builder(common::metadata())
        .listen(driver.addr)
        .bind()
        .await
        .expect_err("the address is in use");

    assert!(matches!(error, Error::Bind { addr, .. } if addr == driver.addr));
    assert!(error.to_string().contains(&driver.addr.to_string()));
}

#[tokio::test]
async fn a_remote_that_stops_responding_is_disconnected() {
    let driver = Driver::start_with(|builder| builder.heartbeat(PING, IDLE)).await;
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();

    // The simulator answers pings only while it reads.
    tokio::time::sleep(IDLE * 3).await;
    assert_eq!(remote.expect_close().await, Ok(Some(1001)));
}

#[tokio::test]
async fn an_idle_connection_is_closed_when_the_timeout_is_over() {
    // The timeout ends between two pings: the close comes when it ends, not at the next ping.
    let (ping, idle) = (Duration::from_millis(300), Duration::from_millis(400));
    let driver = Driver::start_with(|builder| builder.heartbeat(ping, idle)).await;
    let mut remote = RemoteSimulator::builder(driver.addr)
        .timeout(Duration::from_millis(100))
        .connect()
        .await
        .unwrap();

    // Not read, so the ping is not answered. The close is due at 400 ms; the ping after it
    // would be at 600 ms.
    tokio::time::sleep(Duration::from_millis(450)).await;
    assert_eq!(remote.expect_close().await, Ok(Some(1001)));
}

#[tokio::test]
async fn a_quiet_remote_that_answers_pings_stays_connected() {
    let driver = Driver::start_with(|builder| builder.heartbeat(PING, IDLE)).await;
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();

    remote.expect_silence(IDLE * 3).await.unwrap();
    let response = remote.request("get_driver_version", None).await.unwrap();
    assert_eq!(response["code"], 200);
}

#[tokio::test]
async fn an_oversized_message_closes_only_that_connection() {
    let driver = Driver::start_with(|builder| builder.max_message_size(1024)).await;
    let mut sender = RemoteSimulator::connect(driver.addr).await.unwrap();
    let mut other = RemoteSimulator::connect(driver.addr).await.unwrap();

    let message = format!(r#"{{"kind":"event","msg":"{}"}}"#, "x".repeat(2000));
    sender.send_text(&message).await.unwrap();
    sender.expect_close().await.unwrap();

    let response = other.request("get_driver_version", None).await.unwrap();
    assert_eq!(response["code"], 200);
}

#[tokio::test]
async fn connections_over_the_limit_are_refused() {
    let driver = Driver::start_with(|builder| builder.max_connections(2)).await;
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();
    // A connection that never completes its handshake takes a place as well.
    let pending = tokio::net::TcpStream::connect(driver.addr).await.unwrap();

    assert!(RemoteSimulator::connect(driver.addr).await.is_err());
    // The connections that are open are still served.
    let response = remote.request("get_driver_version", None).await.unwrap();
    assert_eq!(response["code"], 200);

    // A place that is free again is taken.
    drop(pending);
    let next = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if let Ok(remote) = RemoteSimulator::connect(driver.addr).await {
                break remote;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    });
    let mut next = next.await.expect("a place is free again");
    let response = next.request("get_driver_version", None).await.unwrap();
    assert_eq!(response["code"], 200);
}

#[tokio::test]
async fn shutdown_closes_connections_with_1001() {
    let driver = Driver::start().await;
    let handle = driver.handle.clone();
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();

    let (closed, result) = tokio::join!(remote.expect_close(), driver.shutdown());
    assert_eq!(closed, Ok(Some(1001)));
    assert!(result.is_ok(), "{result:?}");

    // The handle reports that the driver is gone.
    let result = handle.set_device_state(DeviceState::Connected).await;
    assert!(matches!(result, Err(Error::Stopped)), "{result:?}");
}

#[tokio::test]
async fn dropping_the_run_call_stops_the_driver() {
    let integration = Integration::builder(common::metadata())
        .listen(([127, 0, 0, 1], 0))
        .mdns(false)
        .bind()
        .await
        .unwrap();
    let addr = integration.local_addr();
    let run = tokio::spawn(integration.run());
    let mut remote = RemoteSimulator::connect(addr).await.unwrap();

    run.abort();
    assert_eq!(remote.expect_close().await, Ok(Some(1001)));
}
