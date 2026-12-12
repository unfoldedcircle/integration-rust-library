//! What the end-to-end tests share: a driver that runs in the background.
#![allow(dead_code)] // Not every test file uses everything.

use std::net::SocketAddr;
use std::time::Duration;

use serde_json::Value;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use ucr_integration::{DriverMetadata, Error, Integration, IntegrationBuilder, IntegrationHandle};
use ucr_integration_testing::RemoteSimulator;

pub const TOKEN: &str = "s3cret-token";

/// A running driver.
pub struct Driver {
    pub addr: SocketAddr,
    /// The address for secure WebSocket, if the driver serves it.
    #[cfg(feature = "tls")]
    pub tls_addr: Option<SocketAddr>,
    pub handle: IntegrationHandle,
    shutdown: oneshot::Sender<()>,
    run: JoinHandle<Result<(), Error>>,
}

impl Driver {
    /// Starts a driver without a token on a free local port.
    pub async fn start() -> Self {
        Self::start_with(|builder| builder).await
    }

    /// Starts a driver on a free local port with further settings.
    pub async fn start_with(
        configure: impl FnOnce(IntegrationBuilder) -> IntegrationBuilder,
    ) -> Self {
        // Not advertised: the tests connect by address, and many drivers run at once.
        let builder = Integration::builder(metadata())
            .listen(([127, 0, 0, 1], 0))
            .mdns(false);
        let integration = configure(builder).bind().await.unwrap();
        let addr = integration.local_addr();
        #[cfg(feature = "tls")]
        let tls_addr = integration.tls_local_addr();
        let handle = integration.handle();
        let (shutdown, stop) = oneshot::channel::<()>();
        let run = tokio::spawn(integration.run_until(async {
            let _ = stop.await;
        }));
        Self {
            addr,
            #[cfg(feature = "tls")]
            tls_addr,
            handle,
            shutdown,
            run,
        }
    }

    /// Shuts the driver down and returns what its run call returned.
    pub async fn shutdown(self) -> Result<(), Error> {
        self.shutdown.send(()).unwrap();
        tokio::time::timeout(Duration::from_secs(10), self.run)
            .await
            .expect("the driver shuts down in time")
            .expect("the driver does not panic")
    }
}

pub fn metadata() -> DriverMetadata {
    DriverMetadata::from_json(
        r#"{
            "driver_id": "test-driver",
            "name": { "en": "Test driver" },
            "version": "1.2.3",
            "port": 9988,
            "features": [{ "name": "auth.external_tokens" }]
        }"#,
    )
    .unwrap()
}

/// How long nothing has to arrive before a test takes it that nothing more comes.
const QUIET: Duration = Duration::from_millis(50);

/// Reads what the driver sends until nothing more arrives for a moment, such as the states it
/// sends after a subscription.
pub async fn drain(remote: &mut RemoteSimulator) -> Vec<Value> {
    let mut messages = Vec::new();
    while let Ok(message) = tokio::time::timeout(QUIET, remote.next_message()).await {
        messages.push(message.unwrap());
    }
    messages
}

/// Puts a Remote into standby. An event has no response, and a request would end the standby
/// again, so the test waits a moment for the driver to handle it.
pub async fn enter_standby(remote: &mut RemoteSimulator) {
    remote.send_event("enter_standby", None).await.unwrap();
    tokio::time::sleep(QUIET).await;
}
