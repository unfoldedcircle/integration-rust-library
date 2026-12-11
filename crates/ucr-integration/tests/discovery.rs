//! Capability `device-discovery`, with a stand-in for the `avahi-browse` tool.
#![cfg(unix)]

mod common;

use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::Driver;
use serde_json::json;
use ucr_integration::discovery::{AvahiBrowse, DiscoveryError, MdnsEvent, MdnsQuery};
use ucr_integration::setup::{SetupContext, SetupError};
use ucr_integration_testing::RemoteSimulator;

const WAIT: Duration = Duration::from_secs(2);

/// A provider that runs one of the scripts in `tests/fixtures` as `avahi-browse`.
fn avahi(fixture: &str) -> AvahiBrowse {
    let fixtures = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures");
    AvahiBrowse::with_program(PathBuf::from(fixtures).join(fixture))
}

async fn driver(fixture: &str) -> Driver {
    let provider = avahi(fixture);
    Driver::start_with(|builder| builder.mdns_discovery(provider)).await
}

/// Whether the process that the fixture wrote down for `_hue._tcp` is still running. Only
/// one test browses for that type.
fn fixture_runs() -> Option<bool> {
    let dir = std::env::var("TMPDIR").unwrap_or_else(|_| "/tmp".into());
    let file = format!(
        "{dir}/ucr-avahi-browse-fixture.{}._hue._tcp.pid",
        std::process::id()
    );
    let pid = std::fs::read_to_string(file).ok()?;
    let probe = std::process::Command::new("kill")
        .args(["-0", pid.trim()])
        .output();
    Some(probe.ok()?.status.success())
}

#[tokio::test]
async fn services_are_found_with_avahi_browse_and_the_tool_ends_with_the_browser() {
    let driver = driver("avahi-browse-services").await;
    let discovery = driver.handle.discovery();

    let all = discovery
        .find(MdnsQuery::new("_hue._tcp"), WAIT)
        .await
        .unwrap();
    let names: Vec<&str> = all.iter().map(|service| service.name.as_str()).collect();
    assert_eq!(names, ["Lamp", "Living room"]);

    let bridges = MdnsQuery::new("_hue._tcp.local.").property("modelid", "bsb*");
    let mut browser = discovery.browse(bridges);
    let bridge = loop {
        // Reported once per address the tool resolves; the last has both.
        match tokio::time::timeout(WAIT, browser.next()).await {
            Ok(Ok(MdnsEvent::Found(service))) if service.addresses.len() == 2 => break service,
            Ok(Ok(_)) => {}
            other => panic!("expected the bridge, got {other:?}"),
        }
    };
    assert_eq!(bridge.name, "Living room");
    assert_eq!(bridge.service_type, "_hue._tcp");
    assert_eq!(bridge.hostname, "bridge.local");
    assert_eq!(bridge.port, 443);
    assert_eq!(
        bridge.ip_address(),
        Some("192.168.1.20".parse::<IpAddr>().unwrap())
    );
    assert_eq!(bridge.property("bridgeid"), Some("001788fffe"));
    // The lamp does not match, so nothing else comes.
    assert!(
        tokio::time::timeout(Duration::from_millis(200), browser.next())
            .await
            .is_err()
    );

    assert_eq!(fixture_runs(), Some(true));
    drop(browser);
    let ended = async {
        while fixture_runs() != Some(false) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(5), ended)
        .await
        .expect("the tool is ended when the browser is dropped");
    driver.shutdown().await.unwrap();
}

#[tokio::test]
async fn a_tool_that_cannot_reach_the_daemon_is_a_failure_with_its_complaint() {
    let driver = driver("avahi-browse-no-daemon").await;
    let found = driver
        .handle
        .discovery()
        .find(MdnsQuery::new("_other._tcp"), WAIT)
        .await;
    let Err(DiscoveryError::Failed(problem)) = found else {
        panic!("expected a failure, got {found:?}");
    };
    assert!(problem.starts_with("avahi-browse ended"), "{problem}");
    assert!(problem.ends_with("Daemon not running"), "{problem}");
}

#[tokio::test]
async fn a_tool_that_is_not_installed_makes_discovery_unavailable() {
    let driver = driver("not-installed").await;
    let mut browser = driver
        .handle
        .discovery()
        .browse(MdnsQuery::new("_other._tcp"));
    let error = browser.next().await.unwrap_err();
    assert!(matches!(&error, DiscoveryError::Unavailable(why) if why.contains("not-installed")));
    assert_eq!(browser.next().await, Err(DiscoveryError::Ended));
}

#[tokio::test]
async fn a_setup_flow_discovers_devices() {
    let found = Arc::new(Mutex::new(Vec::new()));
    let seen = found.clone();
    let flow = move |ctx: SetupContext| {
        let seen = seen.clone();
        async move {
            let query = MdnsQuery::new("_bridge._tcp").name("living*");
            let services = ctx
                .discovery()
                // Long enough for the tool to start on a machine that is busy.
                .find(query, Duration::from_millis(1500))
                .await;
            let services = services.map_err(|error| SetupError::other(error.to_string()))?;
            *seen.lock().unwrap() = services;
            Ok(())
        }
    };
    let provider = avahi("avahi-browse-services");
    let driver = Driver::start_with(|builder| builder.mdns_discovery(provider).setup(flow)).await;
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();

    let data = json!({ "setup_data": {} });
    let response = remote.request("setup_driver", Some(data)).await.unwrap();
    assert_eq!(response["code"], 200);
    loop {
        let event = remote.expect_event("driver_setup_change").await.unwrap();
        if event["msg_data"]["event_type"] == "STOP" {
            assert_eq!(event["msg_data"]["state"], "OK");
            break;
        }
    }
    let found = found.lock().unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].name, "Living room");
}
