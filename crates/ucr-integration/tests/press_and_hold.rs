//! Capability `entity-commands`: press-and-hold of a remote entity.

mod common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::Driver;
use serde_json::{Value, json};
use ucr_integration::entity::{CommandError, CommandHandler, EntityHandle, Remote, RemoteCommand};
use ucr_integration_testing::RemoteSimulator;

/// A remote entity that records its commands.
#[derive(Clone, Default)]
struct Tv {
    log: Arc<Mutex<Vec<String>>>,
}

impl Tv {
    /// Waits until the handler got `count` commands, and returns them.
    async fn commands(&self, count: usize) -> Vec<String> {
        let wait = async {
            loop {
                let log = self.log.lock().unwrap().clone();
                if log.len() >= count {
                    return log;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(5), wait)
            .await
            .expect("the commands arrive")
    }
}

impl CommandHandler<Remote> for Tv {
    async fn command(
        &self,
        _: &EntityHandle<Remote>,
        command: RemoteCommand,
    ) -> Result<(), CommandError> {
        let line = match command {
            RemoteCommand::Hold { command, .. } => format!("hold {command}"),
            RemoteCommand::Release {
                command, reason, ..
            } => format!("release {command} {reason:?}"),
            RemoteCommand::Stop { command, .. } => format!("stop {command:?}"),
            RemoteCommand::Send { command, .. } => format!("send {command}"),
            other => format!("{other:?}"),
        };
        self.log.lock().unwrap().push(line);
        Ok(())
    }
}

async fn start() -> (Driver, Tv, RemoteSimulator) {
    let driver = Driver::start().await;
    let tv = Tv::default();
    let entity = Remote::entity("remote.tv", "TV")
        .with_simple_commands(["VOLUME_UP", "MUTE"])
        .with_press_and_hold();
    driver.handle.add_entity(entity, tv.clone()).await.unwrap();
    let remote = RemoteSimulator::connect(driver.addr).await.unwrap();
    (driver, tv, remote)
}

fn send(key: &str, press: bool) -> Option<Value> {
    let mut params = json!({ "command": key, "repeat": 4 });
    if press {
        params["press"] = json!(true);
    }
    Some(
        json!({ "entity_type": "remote", "entity_id": "remote.tv", "cmd_id": "send_cmd", "params": params }),
    )
}

fn stop_send() -> Option<Value> {
    Some(json!({ "entity_type": "remote", "entity_id": "remote.tv", "cmd_id": "stop_send" }))
}

async fn ok(remote: &mut RemoteSimulator, data: Option<Value>) {
    let response = remote.request("entity_command", data).await.unwrap();
    assert_eq!(response["code"], 200, "{response}");
}

#[tokio::test]
async fn the_entity_has_the_feature_stop_send() {
    let (_driver, _tv, mut remote) = start().await;
    let response = remote
        .request("get_available_entities", None)
        .await
        .unwrap();
    let entity = &response["msg_data"]["available_entities"][0];
    assert_eq!(entity["features"], json!(["send_cmd", "stop_send"]));
}

#[tokio::test]
async fn a_held_button_is_a_tap_a_hold_and_a_release() {
    let (_driver, tv, mut remote) = start().await;
    // The press, then the auto-repeats with `press`, then the release without a command.
    ok(&mut remote, send("VOLUME_UP", false)).await;
    for _ in 0..4 {
        ok(&mut remote, send("VOLUME_UP", true)).await;
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    ok(&mut remote, stop_send()).await;
    assert_eq!(
        tv.commands(3).await,
        [
            "send VOLUME_UP",
            "hold VOLUME_UP",
            "release VOLUME_UP Released"
        ]
    );
    // Nothing held: a stop for the driver.
    ok(&mut remote, stop_send()).await;
    assert_eq!(tv.commands(4).await[3], "stop None");
}

#[tokio::test]
async fn a_lost_release_ends_the_hold_after_the_keep_alive_limit() {
    let (_driver, tv, mut remote) = start().await;
    ok(&mut remote, send("VOLUME_UP", true)).await;
    assert_eq!(
        tv.commands(2).await,
        ["hold VOLUME_UP", "release VOLUME_UP KeepAliveTimeout"]
    );
}

#[tokio::test]
async fn a_hold_ends_when_the_remote_disconnects() {
    let (_driver, tv, mut remote) = start().await;
    ok(&mut remote, send("VOLUME_UP", true)).await;
    assert_eq!(tv.commands(1).await, ["hold VOLUME_UP"]);
    drop(remote);
    assert_eq!(tv.commands(2).await[1], "release VOLUME_UP RemoteGone");
}

#[tokio::test]
async fn another_command_releases_the_hold_first() {
    let (_driver, tv, mut remote) = start().await;
    ok(&mut remote, send("VOLUME_UP", true)).await;
    ok(&mut remote, send("MUTE", false)).await;
    assert_eq!(
        tv.commands(3).await,
        ["hold VOLUME_UP", "release VOLUME_UP Replaced", "send MUTE"]
    );
}

#[tokio::test]
async fn a_hold_is_released_when_the_driver_stops() {
    let (driver, tv, mut remote) = start().await;
    ok(&mut remote, send("VOLUME_UP", true)).await;
    assert_eq!(tv.commands(1).await, ["hold VOLUME_UP"]);
    // Keep the hold alive, so that only the stop ends it.
    let keep_alive = tokio::spawn(async move {
        loop {
            if remote
                .request("entity_command", send("VOLUME_UP", true))
                .await
                .is_err()
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    });
    driver.shutdown().await.unwrap();
    assert_eq!(tv.commands(2).await[1], "release VOLUME_UP Shutdown");
    keep_alive.abort();
}
