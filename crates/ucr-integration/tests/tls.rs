//! Capability `websocket-server`: secure WebSocket.
#![cfg(feature = "tls")]

mod common;

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use common::Driver;
use futures_util::{SinkExt, StreamExt};
use rustls::pki_types::{CertificateDer, ServerName};
use rustls::{ClientConfig, RootCertStore};
use serde_json::{Value, json};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;
use tokio_rustls::client::TlsStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{WebSocketStream, client_async};
use ucr_integration::TlsConfig;
use ucr_integration_testing::RemoteSimulator;

const LOCALHOST: [u8; 4] = [127, 0, 0, 1];
const TIMEOUT: Duration = Duration::from_secs(5);

/// A certificate for `localhost` issued for the test, and a client that trusts it.
fn certificate() -> (TlsConfig, TlsConnector) {
    let provider = rustls::crypto::aws_lc_rs::default_provider();
    // An error means another test has installed it.
    let _ = provider.clone().install_default();

    let key = rcgen::KeyPair::generate().unwrap();
    let certificate = rcgen::CertificateParams::new(vec!["localhost".to_owned()])
        .unwrap()
        .self_signed(&key)
        .unwrap();
    let server = TlsConfig::from_pem(certificate.pem(), key.serialize_pem()).unwrap();

    let mut roots = RootCertStore::empty();
    roots
        .add(CertificateDer::from(certificate.der().to_vec()))
        .unwrap();
    let client = ClientConfig::builder_with_provider(Arc::new(provider))
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_root_certificates(roots)
        .with_no_client_auth();
    (server, TlsConnector::from(Arc::new(client)))
}

/// A Remote that is connected with secure WebSocket.
struct SecureRemote {
    ws: WebSocketStream<TlsStream<TcpStream>>,
}

impl SecureRemote {
    async fn connect(addr: SocketAddr, connector: &TlsConnector) -> Self {
        let connecting = async {
            let stream = TcpStream::connect(addr).await.unwrap();
            let name = ServerName::try_from("localhost").unwrap();
            let stream = connector.connect(name, stream).await.unwrap();
            let url = format!("wss://localhost:{}/ws", addr.port());
            let (ws, _) = client_async(url, stream).await.unwrap();
            ws
        };
        let ws = tokio::time::timeout(TIMEOUT, connecting).await.unwrap();
        Self { ws }
    }

    async fn next(&mut self) -> Value {
        let message = tokio::time::timeout(TIMEOUT, self.ws.next()).await;
        match message.unwrap().unwrap().unwrap() {
            Message::Text(text) => serde_json::from_str(&text).unwrap(),
            other => panic!("expected a text message, got {other:?}"),
        }
    }

    /// Checks that the driver serves the connection as it serves a plain one.
    async fn is_served(&mut self) {
        let authentication = self.next().await;
        assert_eq!(authentication["msg"], "authentication");
        assert_eq!(authentication["code"], 200);

        let request = json!({ "kind": "req", "id": 1, "msg": "get_driver_version" });
        let request = Message::text(request.to_string());
        self.ws.send(request).await.unwrap();
        // The driver asks the Remote for its version in between.
        let response = loop {
            let message = self.next().await;
            if message["kind"] == "resp" {
                break message;
            }
        };
        assert_eq!(response["msg"], "driver_version");
        assert_eq!(response["req_id"], 1);
    }
}

#[tokio::test]
async fn plain_and_secure_websocket_are_served_together() {
    let (tls, connector) = certificate();
    let driver = Driver::start_with(|builder| builder.listen_tls((LOCALHOST, 0), tls)).await;
    let secure_addr = driver.tls_addr.expect("the driver has a secure listener");
    assert_ne!(secure_addr, driver.addr);

    let mut secure = SecureRemote::connect(secure_addr, &connector).await;
    secure.is_served().await;
    let mut plain = RemoteSimulator::connect(driver.addr).await.unwrap();
    let response = plain.request("get_driver_version", None).await.unwrap();
    assert_eq!(response["code"], 200);

    plain.close().await;
    drop(secure);
    driver.shutdown().await.unwrap();
}

#[tokio::test]
async fn a_plain_client_on_the_secure_port_is_dropped_and_disturbs_nothing() {
    let (tls, connector) = certificate();
    let driver = Driver::start_with(|builder| builder.listen_tls((LOCALHOST, 0), tls)).await;
    let secure_addr = driver.tls_addr.unwrap();
    let mut before = SecureRemote::connect(secure_addr, &connector).await;
    before.is_served().await;

    let plain = RemoteSimulator::builder(secure_addr)
        .timeout(TIMEOUT)
        .connect()
        .await;
    assert!(plain.is_err(), "a plain connection is not served");

    let mut after = SecureRemote::connect(secure_addr, &connector).await;
    after.is_served().await;
    let request = json!({ "kind": "req", "id": 2, "msg": "get_driver_version" });
    let request = Message::text(request.to_string());
    before.ws.send(request).await.unwrap();
    let response = loop {
        let message = before.next().await;
        if message["kind"] == "resp" {
            break message;
        }
    };
    assert_eq!(response["req_id"], 2);

    driver.shutdown().await.unwrap();
}

#[tokio::test]
async fn a_driver_can_serve_secure_websocket_only() {
    let (tls, connector) = certificate();
    let driver = Driver::start_with(|builder| builder.listen_tls_only((LOCALHOST, 0), tls)).await;
    assert_eq!(driver.tls_addr, Some(driver.addr));

    let mut secure = SecureRemote::connect(driver.addr, &connector).await;
    secure.is_served().await;

    driver.shutdown().await.unwrap();
}

#[tokio::test]
async fn shutdown_closes_secure_connections() {
    let (tls, connector) = certificate();
    let driver = Driver::start_with(|builder| builder.listen_tls((LOCALHOST, 0), tls)).await;
    let mut secure = SecureRemote::connect(driver.tls_addr.unwrap(), &connector).await;
    secure.is_served().await;

    let (stopped, closed) = tokio::join!(driver.shutdown(), async {
        let mut code = None;
        // Reading on answers the close frame; then the connection ends.
        while let Ok(Some(Ok(message))) = tokio::time::timeout(TIMEOUT, secure.ws.next()).await {
            if let Message::Close(Some(frame)) = message {
                code = Some(u16::from(frame.code));
            }
        }
        code
    });
    stopped.unwrap();
    assert_eq!(closed, Some(1001));
}
