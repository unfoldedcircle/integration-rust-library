//! The simulator against a minimal stand-in for a driver.

use std::net::SocketAddr;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio_tungstenite::accept_async;
use tokio_tungstenite::tungstenite::Message;
use ucr_integration_testing::{RemoteSimulator, SimulatorError};

/// Accepts one connection and behaves like a very small driver: it sends `authentication`, asks
/// for the version of the Remote, announces the answer in a `version_received` event, answers
/// every request with a `result` and closes on the event `bye`.
async fn stand_in() -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let mut ws = accept_async(stream).await.unwrap();
        let send = |value: Value| Message::text(value.to_string());

        let authentication =
            json!({ "kind": "resp", "req_id": 0, "msg": "authentication", "code": 200 });
        ws.send(send(authentication)).await.unwrap();
        ws.send(send(
            json!({ "kind": "req", "id": 1, "msg": "get_version" }),
        ))
        .await
        .unwrap();

        while let Some(Ok(frame)) = ws.next().await {
            let Message::Text(text) = frame else { continue };
            let message: Value = serde_json::from_str(&text).unwrap();
            let reply = match message["kind"].as_str() {
                Some("resp") => json!({
                    "kind": "event", "msg": "version_received", "msg_data": message["msg_data"]
                }),
                Some("req") => json!({
                    "kind": "resp", "req_id": message["id"], "msg": "result", "code": 200,
                    "msg_data": { "echo": message["msg"] }
                }),
                _ if message["msg"] == "bye" => break,
                _ => json!({ "kind": "event", "msg": "seen", "msg_data": message["msg"] }),
            };
            ws.send(send(reply)).await.unwrap();
        }
        ws.close(None).await.unwrap();
    });
    addr
}

#[tokio::test]
async fn requests_events_and_automatic_answers() {
    let mut remote = RemoteSimulator::connect(stand_in().await).await.unwrap();

    // The simulator answered `get_version` by itself.
    let event = remote.expect_event("version_received").await.unwrap();
    assert_eq!(event["msg_data"]["model"], "UCR3");

    // An event that arrives before the response is kept.
    remote.send_event("hello", None).await.unwrap();
    let response = remote
        .request("get_something", Some(json!({ "a": 1 })))
        .await
        .unwrap();
    assert_eq!(response["msg_data"]["echo"], "get_something");
    assert_eq!(response["req_id"], 1);
    let event = remote.next_message().await.unwrap();
    assert_eq!(event["msg"], "seen");

    remote
        .expect_silence(Duration::from_millis(50))
        .await
        .unwrap();

    remote.send_event("bye", None).await.unwrap();
    assert_eq!(remote.expect_close().await, Ok(None));
}

#[tokio::test]
async fn manual_mode_returns_everything() {
    let mut remote = RemoteSimulator::builder(stand_in().await)
        .manual_authentication()
        .manual_answers()
        .timeout(Duration::from_millis(200))
        .connect()
        .await
        .unwrap();

    assert_eq!(
        remote.next_message().await.unwrap()["msg"],
        "authentication"
    );
    assert_eq!(remote.next_message().await.unwrap()["msg"], "get_version");
    assert_eq!(
        remote.next_message().await,
        Err(SimulatorError::Timeout("a message".into()))
    );
    assert_eq!(
        remote.expect_event("never").await,
        Err(SimulatorError::Timeout("the event `never`".into()))
    );
    remote.close().await;
}

#[tokio::test]
async fn nothing_listens() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    drop(listener);
    assert!(matches!(
        RemoteSimulator::connect(addr).await,
        Err(SimulatorError::Connection(_))
    ));
}
