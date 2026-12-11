//! Capability `mdns-advertisement`.
//!
//! The test needs multicast networking, which build machines often lack. Run it with
//! `cargo test --test mdns -- --ignored`.
#![cfg(feature = "mdns")]

mod common;

use std::time::Duration;

use mdns_sd::{ServiceDaemon, ServiceEvent};
use tokio::sync::oneshot;
use ucr_integration::Integration;

const SERVICE_TYPE: &str = "_uc-integration._tcp.local.";
const INSTANCE: &str = "test-driver._uc-integration._tcp.local.";

#[tokio::test]
#[ignore = "needs multicast networking"]
async fn a_running_driver_is_found_and_withdrawn_at_shutdown() {
    let integration = Integration::builder(common::metadata())
        .listen(([0, 0, 0, 0], 0))
        .auth_token(common::TOKEN)
        .mdns(true)
        .bind()
        .await
        .unwrap();
    let port = integration.local_addr().port();
    let (stop, stopped) = oneshot::channel::<()>();
    let run = tokio::spawn(integration.run_until(async {
        let _ = stopped.await;
    }));

    let browser = ServiceDaemon::new().unwrap();
    let events = browser.browse(SERVICE_TYPE).unwrap();
    let next = async || {
        let event = tokio::time::timeout(Duration::from_secs(10), events.recv_async()).await;
        event.expect("an mDNS event in time").unwrap()
    };

    let service = loop {
        if let ServiceEvent::ServiceResolved(service) = next().await
            && service.get_fullname() == INSTANCE
        {
            break service;
        }
    };
    assert_eq!(service.get_port(), port);
    assert_eq!(service.get_property_val_str("name"), Some("Test driver"));
    assert_eq!(service.get_property_val_str("ver"), Some("1.2.3"));
    assert_eq!(service.get_property_val_str("pwd"), Some("true"));
    assert!(service.get_property_val_str("ver_api").is_some());

    stop.send(()).unwrap();
    run.await.unwrap().unwrap();
    loop {
        if let ServiceEvent::ServiceRemoved(_, fullname) = next().await
            && fullname == INSTANCE
        {
            break;
        }
    }
    browser.shutdown().unwrap();
}
