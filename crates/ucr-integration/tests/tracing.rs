//! Capability `message-tracing`.

mod common;

use std::io;
use std::sync::{Arc, Mutex};

use common::{Driver, TOKEN};
use serde_json::json;
use tracing::Level;
use tracing::subscriber::DefaultGuard;
use tracing_subscriber::fmt::MakeWriter;
use ucr_integration::MessageTracing;
use ucr_integration_testing::RemoteSimulator;

const TARGET: &str = "ucr_integration::msg";

/// Collects everything that is logged at debug level and above on this thread, which is where
/// the test and the driver's tasks run.
#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<u8>>>);

impl Log {
    fn capture() -> (Self, DefaultGuard) {
        let log = Self::default();
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(Level::DEBUG)
            .with_ansi(false)
            .with_writer(log.clone())
            .finish();
        (log, tracing::subscriber::set_default(subscriber))
    }

    fn text(&self) -> String {
        String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
    }

    /// The lines of traced messages.
    fn traced(&self) -> Vec<String> {
        let lines = self.text();
        let traced = lines.lines().filter(|line| line.contains(TARGET));
        traced.map(str::to_owned).collect()
    }
}

impl io::Write for Log {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl<'a> MakeWriter<'a> for Log {
    type Writer = Self;

    fn make_writer(&'a self) -> Self::Writer {
        self.clone()
    }
}

async fn driver(tracing: MessageTracing) -> Driver {
    Driver::start_with(|builder| builder.message_tracing(tracing)).await
}

#[tokio::test]
async fn incoming_tracing_logs_only_what_the_remote_sends() {
    let (log, _guard) = Log::capture();
    let driver = driver(MessageTracing::Incoming).await;
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();
    remote.request("get_driver_version", None).await.unwrap();

    let traced = log.traced();
    assert!(!traced.is_empty());
    let request = traced
        .iter()
        .find(|l| l.contains(r#""msg":"get_driver_version""#));
    let request = request.expect("the request is traced");
    assert!(request.contains("DEBUG"), "{request}");
    assert!(request.contains(r#"direction="in""#), "{request}");
    assert!(request.contains("conn{"), "{request}");
    assert!(
        traced.iter().all(|l| !l.contains(r#"direction="out""#)),
        "{traced:?}"
    );
    assert!(
        traced
            .iter()
            .all(|l| !l.contains(r#""msg":"driver_version""#)),
        "{traced:?}"
    );
}

#[tokio::test]
async fn outgoing_tracing_logs_only_what_the_driver_sends() {
    let (log, _guard) = Log::capture();
    let driver = driver(MessageTracing::Outgoing).await;
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();
    remote.request("get_driver_version", None).await.unwrap();

    let traced = log.traced();
    assert!(
        traced
            .iter()
            .any(|l| l.contains(r#""msg":"driver_version""#)),
        "{traced:?}"
    );
    assert!(
        traced.iter().all(|l| l.contains(r#"direction="out""#)),
        "{traced:?}"
    );
}

#[tokio::test]
async fn all_traces_both_directions() {
    let (log, _guard) = Log::capture();
    let driver = driver(MessageTracing::All).await;
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();
    remote.request("get_driver_version", None).await.unwrap();
    let traced = log.traced();
    assert!(
        traced.iter().any(|l| l.contains(r#"direction="in""#)),
        "{traced:?}"
    );
    assert!(
        traced.iter().any(|l| l.contains(r#"direction="out""#)),
        "{traced:?}"
    );
}

// A test of its own: the driver of another test in the same thread may still trace.
#[tokio::test]
async fn off_traces_nothing() {
    let (log, _guard) = Log::capture();
    let driver = Driver::start().await;
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();
    remote.request("get_driver_version", None).await.unwrap();
    assert!(!log.text().is_empty(), "other log lines are written");
    assert_eq!(log.traced(), Vec::<String>::new());
}

#[tokio::test]
async fn traced_messages_contain_no_secrets() {
    let (log, _guard) = Log::capture();
    let driver = Driver::start_with(|builder| {
        builder
            .auth_token(TOKEN)
            .message_tracing(MessageTracing::All)
    })
    .await;
    let mut remote = RemoteSimulator::builder(driver.addr)
        .manual_authentication()
        .connect()
        .await
        .unwrap();

    let token = json!({ "token": TOKEN });
    let response = remote.request("auth", Some(token)).await.unwrap();
    assert_eq!(response["code"], 200);
    let values = json!({ "input_values": { "api_key": "key-4711", "host": "10.0.0.2" } });
    remote
        .request("set_driver_user_data", Some(values))
        .await
        .unwrap();

    let text = log.text();
    let traced = log.traced();
    assert!(
        traced.iter().any(|l| l.contains(r#""token":"***""#)),
        "{traced:?}"
    );
    assert!(
        traced.iter().any(|l| l.contains(r#""api_key":"***""#)),
        "{traced:?}"
    );
    for secret in [TOKEN, "key-4711", "10.0.0.2"] {
        assert!(!text.contains(secret), "{secret} is logged: {text}");
    }
}

#[tokio::test]
async fn without_tracing_no_message_content_is_logged() {
    let (log, _guard) = Log::capture();
    let driver = Driver::start().await;
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();

    // Malformed: it has no message name. And not valid JSON at all.
    remote
        .send_text(r#"{"kind":"req","id":1,"msg_data":{"token":"tok-4711"}}"#)
        .await
        .unwrap();
    assert_eq!(remote.next_message().await.unwrap()["code"], 400);
    remote.send_text("token=tok-4711").await.unwrap();
    assert_eq!(remote.next_message().await.unwrap()["code"], 400);
    remote
        .request("make_coffee", Some(json!({ "password": "pw-4711" })))
        .await
        .unwrap();

    let text = log.text();
    assert!(text.contains("malformed message"), "{text}");
    // The whole secrets: their digits alone can be part of a port number in the log.
    for secret in ["tok-4711", "pw-4711"] {
        assert!(!text.contains(secret), "{secret} is logged: {text}");
    }
}
