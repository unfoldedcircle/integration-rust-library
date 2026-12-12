//! Capability `entity-commands`.

mod common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::Driver;
use serde_json::{Value, json};
use tokio::sync::Notify;
use ucr_integration::entity::{
    CommandError, CommandHandler, EntityHandle, Raw, RawCommand, Switch, SwitchCommand, SwitchState,
};
use ucr_integration_testing::RemoteSimulator;

fn command(entity_id: &str, cmd_id: &str) -> Option<Value> {
    Some(json!({ "entity_type": "switch", "entity_id": entity_id, "cmd_id": cmd_id }))
}

/// A switch that records its commands and reports the new state.
#[derive(Clone, Default)]
struct Lamp {
    commands: Arc<Mutex<Vec<SwitchCommand>>>,
}

impl CommandHandler<Switch> for Lamp {
    async fn command(
        &self,
        entity: &EntityHandle<Switch>,
        command: SwitchCommand,
    ) -> Result<(), CommandError> {
        let state = match command {
            SwitchCommand::On => SwitchState::On,
            SwitchCommand::Off => SwitchState::Off,
            _ => {
                return Err(CommandError::ServiceUnavailable(
                    "the lamp is offline".into(),
                ));
            }
        };
        self.commands.lock().unwrap().push(command);
        entity.update(state).await.ok();
        Ok(())
    }
}

#[tokio::test]
async fn a_command_reaches_the_handler_and_the_state_change_reaches_the_remote() {
    let driver = Driver::start().await;
    let lamp = Lamp::default();
    let entity = Switch::entity("switch.lamp", "Lamp");
    driver
        .handle
        .add_entity(entity, lamp.clone())
        .await
        .unwrap();
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();
    remote.request("subscribe_events", None).await.unwrap();
    common::drain(&mut remote).await;

    let response = remote
        .request("entity_command", command("switch.lamp", "on"))
        .await
        .unwrap();
    assert_eq!(response["msg"], "result");
    assert_eq!(response["code"], 200);
    assert_eq!(*lamp.commands.lock().unwrap(), [SwitchCommand::On]);

    let event = remote.expect_event("entity_change").await.unwrap();
    assert_eq!(event["msg_data"]["attributes"], json!({ "state": "ON" }));
}

#[tokio::test]
async fn invalid_commands_do_not_reach_the_handler() {
    let driver = Driver::start().await;
    let lamp = Lamp::default();
    let entity = Switch::entity("switch.lamp", "Lamp");
    driver
        .handle
        .add_entity(entity, lamp.clone())
        .await
        .unwrap();
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();

    let cases = [
        (command("switch.unknown", "on"), 404, "NOT_FOUND"),
        (command("switch.lamp", "fly"), 501, "NOT_IMPLEMENTED"),
        (
            Some(json!({ "entity_id": "switch.lamp" })),
            400,
            "BAD_REQUEST",
        ),
        (Some(json!({ "cmd_id": "on" })), 400, "BAD_REQUEST"),
    ];
    for (data, status, code) in cases {
        let response = remote.request("entity_command", data).await.unwrap();
        assert_eq!(response["msg"], "result");
        assert_eq!(response["code"], status);
        assert_eq!(response["msg_data"]["code"], code);
    }
    assert!(lamp.commands.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_handler_error_is_sent_to_the_remote() {
    let driver = Driver::start().await;
    let entity = Switch::entity("switch.lamp", "Lamp");
    driver
        .handle
        .add_entity(entity, Lamp::default())
        .await
        .unwrap();
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();

    let toggle = command("switch.lamp", "toggle");
    let response = remote.request("entity_command", toggle).await.unwrap();
    assert_eq!(response["code"], 503);
    assert_eq!(
        response["msg_data"],
        json!({
            "code": "SERVICE_UNAVAILABLE",
            "message": "service unavailable: the lamp is offline"
        })
    );
}

#[tokio::test]
async fn a_panicking_handler_fails_only_that_command() {
    let driver = Driver::start().await;
    let handler = |_: EntityHandle<Switch>, command: SwitchCommand| async move {
        assert!(command != SwitchCommand::Off, "off is not possible");
        Ok(())
    };
    let entity = Switch::entity("switch.fragile", "Fragile");
    driver.handle.add_entity(entity, handler).await.unwrap();
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();

    let off = command("switch.fragile", "off");
    let response = remote.request("entity_command", off).await.unwrap();
    assert_eq!(response["code"], 500);
    assert_eq!(response["msg_data"]["code"], "SERVER_ERROR");

    let on = command("switch.fragile", "on");
    let response = remote.request("entity_command", on).await.unwrap();
    assert_eq!(response["code"], 200);
}

#[tokio::test]
async fn a_handler_that_hangs_is_answered_with_a_timeout() {
    let timeout = Duration::from_millis(100);
    let driver = Driver::start_with(|builder| builder.command_timeout(timeout)).await;
    let handler = |_: EntityHandle<Switch>, command: SwitchCommand| async move {
        if command == SwitchCommand::Toggle {
            std::future::pending::<()>().await;
        }
        Ok(())
    };
    let entity = Switch::entity("switch.slow", "Slow");
    driver.handle.add_entity(entity, handler).await.unwrap();
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();

    let toggle = command("switch.slow", "toggle");
    let response = remote.request("entity_command", toggle).await.unwrap();
    assert_eq!(response["code"], 408);
    assert_eq!(response["msg_data"]["code"], "TIMEOUT");

    let on = command("switch.slow", "on");
    let response = remote.request("entity_command", on).await.unwrap();
    assert_eq!(response["code"], 200);
}

/// A handler for raw entities that records when a command starts and ends, and holds the
/// command `wait` until the test releases it.
#[derive(Clone, Default)]
struct Recorder {
    log: Arc<Mutex<Vec<String>>>,
    release: Arc<Notify>,
}

impl CommandHandler<Raw> for Recorder {
    async fn command(
        &self,
        entity: &EntityHandle<Raw>,
        command: RawCommand,
    ) -> Result<(), CommandError> {
        let name = format!("{} {}", entity.id(), command.cmd_id);
        self.log.lock().unwrap().push(format!("start {name}"));
        if command.cmd_id == "wait" {
            self.release.notified().await;
        } else {
            // Long enough that a second command would overtake if it could.
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        self.log.lock().unwrap().push(format!("end {name}"));
        Ok(())
    }
}

#[tokio::test]
async fn commands_of_one_entity_run_in_order() {
    let driver = Driver::start().await;
    let recorder = Recorder::default();
    let entity = Raw::entity("remote", "a", "A");
    driver
        .handle
        .add_entity(entity, recorder.clone())
        .await
        .unwrap();
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();

    let first = remote
        .send_request("entity_command", command("a", "one"))
        .await
        .unwrap();
    let second = remote
        .send_request("entity_command", command("a", "two"))
        .await
        .unwrap();
    for id in [first, second] {
        let response = remote.next_message().await.unwrap();
        assert_eq!(
            (&response["req_id"], &response["code"]),
            (&json!(id), &json!(200))
        );
    }
    assert_eq!(
        *recorder.log.lock().unwrap(),
        ["start a one", "end a one", "start a two", "end a two"]
    );
}

#[tokio::test]
async fn a_running_command_holds_up_nothing_else() {
    let driver = Driver::start().await;
    let recorder = Recorder::default();
    for id in ["a", "b"] {
        let entity = Raw::entity("remote", id, id);
        driver
            .handle
            .add_entity(entity, recorder.clone())
            .await
            .unwrap();
    }
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();

    let waiting = remote
        .send_request("entity_command", command("a", "wait"))
        .await
        .unwrap();
    // Another entity and other requests are served meanwhile.
    let response = remote
        .request("entity_command", command("b", "go"))
        .await
        .unwrap();
    assert_eq!(response["code"], 200);
    let response = remote.request("get_driver_version", None).await.unwrap();
    assert_eq!(response["code"], 200);
    assert_eq!(
        *recorder.log.lock().unwrap(),
        ["start a wait", "start b go", "end b go"]
    );

    recorder.release.notify_one();
    let response = remote.next_message().await.unwrap();
    assert_eq!(
        (&response["req_id"], &response["code"]),
        (&json!(waiting), &json!(200))
    );
}

/// The next response, skipping events such as `entity_removed`.
async fn next_response(remote: &mut RemoteSimulator) -> Value {
    loop {
        let message = remote.next_message().await.unwrap();
        if message["kind"] == "resp" {
            return message;
        }
    }
}

#[tokio::test]
async fn more_than_32_waiting_commands_are_refused() {
    let driver = Driver::start().await;
    let recorder = Recorder::default();
    let entity = Raw::entity("remote", "a", "A");
    let entity = driver
        .handle
        .add_entity(entity, recorder.clone())
        .await
        .unwrap();
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();

    // One command runs and 32 wait.
    let running = remote
        .send_request("entity_command", command("a", "wait"))
        .await
        .unwrap();
    while recorder.log.lock().unwrap().is_empty() {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    for _ in 0..32 {
        remote
            .send_request("entity_command", command("a", "go"))
            .await
            .unwrap();
    }
    let response = remote
        .request("entity_command", command("a", "go"))
        .await
        .unwrap();
    assert_eq!(response["code"], 503);
    assert_eq!(response["msg_data"]["code"], "SERVICE_UNAVAILABLE");

    // Removing the entity lets the running command finish; the waiting ones are then answered
    // as not found.
    entity.remove().await.unwrap();
    recorder.release.notify_one();
    let response = next_response(&mut remote).await;
    assert_eq!(
        (&response["req_id"], &response["code"]),
        (&json!(running), &json!(200))
    );
    for _ in 0..32 {
        assert_eq!(next_response(&mut remote).await["code"], 404);
    }
}
