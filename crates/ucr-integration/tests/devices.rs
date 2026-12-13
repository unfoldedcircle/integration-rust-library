//! Capability `device-lifecycle`.

mod common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::Driver;
use serde_json::{Value, json};
use tokio::sync::Notify;
use ucr_integration::entity::{
    CommandError, CommandHandler, EntityHandle, Raw, RawCommand, Switch, SwitchCommand, SwitchState,
};
use ucr_integration::{DeviceConnection, DeviceHandle, DeviceState, Error, Wanted};
use ucr_integration_testing::RemoteSimulator;

const SILENCE: Duration = Duration::from_millis(100);
const SOON: Duration = Duration::from_secs(2);

async fn ignore(_: EntityHandle<Switch>, _: SwitchCommand) -> Result<(), CommandError> {
    Ok(())
}

async fn add_switch(device: &DeviceHandle, id: &str, state: SwitchState) -> EntityHandle<Switch> {
    let handler = ignore as fn(EntityHandle<Switch>, SwitchCommand) -> _;
    let entity = Switch::entity(id, id).with_attributes(state);
    device.add_entity(entity, handler).await.unwrap()
}

async fn subscribe(remote: &mut RemoteSimulator, ids: &[&str]) {
    let ids = json!({ "entity_ids": ids });
    let response = remote.request("subscribe_events", Some(ids)).await.unwrap();
    assert_eq!(response["code"], 200);
    common::drain(remote).await;
}

/// The state of an entity in the next `entity_change` event.
async fn next_state(remote: &mut RemoteSimulator) -> (String, Value) {
    let event = remote.expect_event("entity_change").await.unwrap();
    let data = &event["msg_data"];
    (
        data["entity_id"].as_str().unwrap().to_owned(),
        data["attributes"]["state"].clone(),
    )
}

async fn expect_wanted(wanted: &mut Wanted, value: bool) {
    let reached = tokio::time::timeout(SOON, wanted.wait_for(value)).await;
    reached.expect("the wanted signal changes in time").unwrap();
    assert_eq!(wanted.get(), value);
}

#[tokio::test]
async fn devices_group_entities_and_are_removed_with_them() {
    let driver = Driver::start().await;
    let bridge = driver.handle.add_device("bridge-1").await.unwrap();
    assert_eq!(bridge.id(), "bridge-1");
    add_switch(&bridge, "a", SwitchState::On).await;
    add_switch(&bridge, "b", SwitchState::Off).await;

    let error = driver.handle.add_device("bridge-1").await.unwrap_err();
    assert!(
        matches!(&error, Error::DuplicateDevice(id) if id == "bridge-1"),
        "{error}"
    );
    assert!(error.to_string().contains("bridge-1"));

    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();
    let response = remote
        .request("get_available_entities", None)
        .await
        .unwrap();
    assert_eq!(
        response["msg_data"]["available_entities"]
            .as_array()
            .unwrap()
            .len(),
        2
    );

    let mut wanted = bridge.wanted();
    bridge.remove().await.unwrap();
    let response = remote
        .request("get_available_entities", None)
        .await
        .unwrap();
    assert_eq!(response["msg_data"]["available_entities"], json!([]));

    // What is left of a removed device.
    bridge.remove().await.unwrap();
    bridge
        .set_connection(DeviceConnection::Connected)
        .await
        .unwrap();
    let handler = ignore as fn(EntityHandle<Switch>, SwitchCommand) -> _;
    let error = bridge
        .add_entity(Switch::entity("c", "C"), handler)
        .await
        .unwrap_err();
    assert!(
        matches!(&error, Error::UnknownDevice(id) if id == "bridge-1"),
        "{error}"
    );
    assert!(matches!(wanted.changed().await, Err(Error::Stopped)));
}

#[tokio::test]
async fn entities_follow_the_connection_of_their_device() {
    let driver = Driver::start().await;
    let bridge = driver.handle.add_device("bridge-1").await.unwrap();
    let a = add_switch(&bridge, "a", SwitchState::On).await;
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();
    subscribe(&mut remote, &["a"]).await;

    bridge
        .set_connection(DeviceConnection::Unreachable)
        .await
        .unwrap();
    assert_eq!(
        next_state(&mut remote).await,
        ("a".to_owned(), json!("UNAVAILABLE"))
    );
    let response = remote.request("get_entity_states", None).await.unwrap();
    assert_eq!(
        response["msg_data"][0]["attributes"],
        json!({ "state": "UNAVAILABLE" })
    );

    // What the driver reports meanwhile is kept and shown when the device is back.
    a.update(SwitchState::Off).await.unwrap();
    remote.expect_silence(SILENCE).await.unwrap();
    bridge
        .set_connection(DeviceConnection::Connected)
        .await
        .unwrap();
    assert_eq!(
        next_state(&mut remote).await,
        ("a".to_owned(), json!("OFF"))
    );

    // Disconnecting on purpose leaves the entities as they are.
    bridge
        .set_connection(DeviceConnection::Disconnected)
        .await
        .unwrap();
    remote.expect_silence(SILENCE).await.unwrap();
}

#[tokio::test]
async fn a_device_connection_does_not_change_the_device_state_of_the_driver() {
    let driver = Driver::start().await;
    let first = driver.handle.add_device("first").await.unwrap();
    let second = driver.handle.add_device("second").await.unwrap();
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();
    let state = async |remote: &mut RemoteSimulator| {
        remote.send_request("get_device_state", None).await.unwrap();
        let event = remote.expect_event("device_state").await.unwrap();
        event["msg_data"]["state"].as_str().unwrap().to_owned()
    };

    // Whatever its devices do, the driver is connected and sends no device state.
    for (device, connection) in [
        (&first, DeviceConnection::Unreachable),
        (&second, DeviceConnection::Connecting),
        (&second, DeviceConnection::Connected),
        (&second, DeviceConnection::Disconnected),
    ] {
        device.set_connection(connection).await.unwrap();
    }
    second.remove().await.unwrap();
    remote.expect_silence(SILENCE).await.unwrap();
    assert_eq!(state(&mut remote).await, "CONNECTED");

    // The state the driver sets is the state, whatever its devices do then.
    driver
        .handle
        .set_device_state(DeviceState::Error)
        .await
        .unwrap();
    let event = remote.expect_event("device_state").await.unwrap();
    assert_eq!(event["msg_data"]["state"], "ERROR");
    first
        .set_connection(DeviceConnection::Connected)
        .await
        .unwrap();
    remote.expect_silence(SILENCE).await.unwrap();
    assert_eq!(state(&mut remote).await, "ERROR");
}

#[tokio::test]
async fn a_device_is_wanted_while_a_remote_uses_it() {
    let driver = Driver::start().await;
    let used = driver.handle.add_device("used").await.unwrap();
    let unused = driver.handle.add_device("unused").await.unwrap();
    add_switch(&used, "a", SwitchState::On).await;
    add_switch(&unused, "b", SwitchState::On).await;
    let mut wanted = used.wanted();
    assert!(!wanted.get());

    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();
    subscribe(&mut remote, &["a"]).await;
    expect_wanted(&mut wanted, true).await;
    assert!(!unused.wanted().get());

    remote.send_event("enter_standby", None).await.unwrap();
    expect_wanted(&mut wanted, false).await;
    remote.send_event("exit_standby", None).await.unwrap();
    expect_wanted(&mut wanted, true).await;

    remote.send_event("disconnect", None).await.unwrap();
    expect_wanted(&mut wanted, false).await;
    remote.send_event("connect", None).await.unwrap();
    expect_wanted(&mut wanted, true).await;

    remote.close().await;
    expect_wanted(&mut wanted, false).await;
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
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        self.log.lock().unwrap().push(format!("end {name}"));
        Ok(())
    }
}

fn command(entity_id: &str, cmd_id: &str) -> Option<Value> {
    Some(json!({ "entity_id": entity_id, "cmd_id": cmd_id }))
}

#[tokio::test]
async fn commands_of_a_device_run_in_order_and_devices_run_independently() {
    let driver = Driver::start().await;
    let recorder = Recorder::default();
    let first = driver.handle.add_device("first").await.unwrap();
    let second = driver.handle.add_device("second").await.unwrap();
    for (device, id) in [(&first, "a1"), (&first, "a2"), (&second, "b1")] {
        let entity = Raw::entity("remote", id, id);
        device.add_entity(entity, recorder.clone()).await.unwrap();
    }
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();

    // Two entities of one device: the second command waits for the first.
    let waiting = remote
        .send_request("entity_command", command("a1", "wait"))
        .await
        .unwrap();
    let queued = remote
        .send_request("entity_command", command("a2", "go"))
        .await
        .unwrap();
    // Another device does not wait.
    let response = remote
        .request("entity_command", command("b1", "go"))
        .await
        .unwrap();
    assert_eq!(response["code"], 200);
    assert_eq!(
        *recorder.log.lock().unwrap(),
        ["start a1 wait", "start b1 go", "end b1 go"]
    );

    recorder.release.notify_one();
    for id in [waiting, queued] {
        let response = remote.next_message().await.unwrap();
        assert_eq!(
            (&response["req_id"], &response["code"]),
            (&json!(id), &json!(200))
        );
    }
    assert_eq!(
        recorder.log.lock().unwrap()[3..],
        ["end a1 wait", "start a2 go", "end a2 go"]
    );
}

#[tokio::test]
async fn a_failed_second_add_on_a_device_leaves_the_entity_working() {
    let driver = Driver::start().await;
    let bridge = driver.handle.add_device("bridge-1").await.unwrap();
    let (first, second) = (Recorder::default(), Recorder::default());
    let entity = || Raw::entity("remote", "a", "a");
    bridge.add_entity(entity(), first.clone()).await.unwrap();

    let error = bridge
        .add_entity(entity(), second.clone())
        .await
        .unwrap_err();
    assert!(
        matches!(&error, Error::DuplicateEntity(id) if id == "a"),
        "{error}"
    );

    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();
    let response = remote
        .request("entity_command", command("a", "go"))
        .await
        .unwrap();
    assert_eq!(response["code"], 200);
    assert_eq!(*first.log.lock().unwrap(), ["start a go", "end a go"]);
    assert!(second.log.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_handler_adds_entities_to_its_own_device() {
    let driver = Driver::start().await;
    let bridge = driver.handle.add_device("bridge-1").await.unwrap();
    let device = bridge.clone();
    let rescan = move |_: EntityHandle<Raw>, _: RawCommand| {
        let device = device.clone();
        async move {
            for n in 0..20 {
                add_switch(&device, &format!("found-{n}"), SwitchState::Off).await;
            }
            Ok(())
        }
    };
    bridge
        .add_entity(Raw::entity("remote", "scanner", "Scanner"), rescan)
        .await
        .unwrap();

    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();
    let response = remote
        .request("entity_command", command("scanner", "rescan"))
        .await
        .unwrap();
    assert_eq!(response["code"], 200);
    let response = remote
        .request("get_available_entities", None)
        .await
        .unwrap();
    let available = response["msg_data"]["available_entities"]
        .as_array()
        .unwrap();
    assert_eq!(available.len(), 21);
}

#[tokio::test]
async fn waiting_commands_do_not_reach_an_entity_added_again() {
    let driver = Driver::start().await;
    let bridge = driver.handle.add_device("bridge-1").await.unwrap();
    let (old, new) = (Recorder::default(), Recorder::default());
    bridge
        .add_entity(Raw::entity("remote", "a1", "a1"), old.clone())
        .await
        .unwrap();
    let a2 = bridge
        .add_entity(Raw::entity("remote", "a2", "a2"), old.clone())
        .await
        .unwrap();
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();

    let busy = remote
        .send_request("entity_command", command("a1", "wait"))
        .await
        .unwrap();
    let waiting = remote
        .send_request("entity_command", command("a2", "go"))
        .await
        .unwrap();
    tokio::time::sleep(SILENCE).await;
    a2.remove().await.unwrap();
    bridge
        .add_entity(Raw::entity("remote", "a2", "a2"), new.clone())
        .await
        .unwrap();
    old.release.notify_one();

    let mut codes = Vec::new();
    for _ in 0..2 {
        let response = remote.next_message().await.unwrap();
        if response["kind"] == "resp" {
            codes.push((response["req_id"].clone(), response["code"].clone()));
        }
    }
    assert_eq!(
        codes,
        [(json!(busy), json!(200)), (json!(waiting), json!(404))]
    );
    assert!(new.log.lock().unwrap().is_empty());
}

#[tokio::test]
async fn the_handle_of_a_removed_device_changes_nothing() {
    let driver = Driver::start().await;
    let old = driver.handle.add_device("bridge-1").await.unwrap();
    old.remove().await.unwrap();
    let bridge = driver.handle.add_device("bridge-1").await.unwrap();
    add_switch(&bridge, "a", SwitchState::On).await;
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();
    subscribe(&mut remote, &["a"]).await;

    let handler = ignore as fn(EntityHandle<Switch>, SwitchCommand) -> _;
    let error = old
        .add_entity(Switch::entity("b", "b"), handler)
        .await
        .unwrap_err();
    assert!(
        matches!(&error, Error::UnknownDevice(id) if id == "bridge-1"),
        "{error}"
    );

    old.set_connection(DeviceConnection::Unreachable)
        .await
        .unwrap();
    // Removing it again does not remove the new device.
    old.remove().await.unwrap();
    remote.expect_silence(SILENCE).await.unwrap();
    let states = remote.request("get_entity_states", None).await.unwrap();
    assert_eq!(states["msg_data"][0]["entity_id"], "a");
}

#[tokio::test]
async fn the_handle_of_a_removed_entity_changes_nothing() {
    let driver = Driver::start().await;
    let bridge = driver.handle.add_device("bridge-1").await.unwrap();
    let old = add_switch(&bridge, "a", SwitchState::On).await;
    old.remove().await.unwrap();
    let new = add_switch(&bridge, "a", SwitchState::Off).await;
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();
    subscribe(&mut remote, &["a"]).await;

    // Neither an update, a new definition nor a remove reaches the new entity.
    old.update(SwitchState::On).await.unwrap();
    let error = old.redefine(Switch::entity("a", "Old")).await.unwrap_err();
    assert!(
        matches!(&error, Error::UnknownEntity(id) if id == "a"),
        "{error}"
    );
    old.remove().await.unwrap();
    remote.expect_silence(SILENCE).await.unwrap();
    let states = remote.request("get_entity_states", None).await.unwrap();
    assert_eq!(states["msg_data"][0]["attributes"]["state"], "OFF");

    // The new handle works.
    new.update(SwitchState::On).await.unwrap();
    let (id, attributes) = next_state(&mut remote).await;
    assert_eq!((id.as_str(), attributes), ("a", json!("ON")));
}

#[tokio::test]
async fn a_device_is_woken_each_time_a_remote_starts_to_use_it() {
    let driver = Driver::start().await;
    let bridge = driver.handle.add_device("bridge-1").await.unwrap();
    add_switch(&bridge, "a", SwitchState::On).await;
    let mut wanted = bridge.wanted();
    let woken = async |wanted: &mut Wanted| {
        let woken = tokio::time::timeout(SOON, wanted.woken()).await;
        woken.expect("a wake in time").unwrap();
    };
    let asleep = async |wanted: &mut Wanted| {
        let woken = tokio::time::timeout(SILENCE, wanted.woken()).await;
        assert!(woken.is_err(), "an unexpected wake");
    };

    let mut first = RemoteSimulator::connect(driver.addr).await.unwrap();
    asleep(&mut wanted).await;
    subscribe(&mut first, &["a"]).await;
    woken(&mut wanted).await;
    asleep(&mut wanted).await;

    // A second Remote, while the device is wanted already.
    let mut second = RemoteSimulator::connect(driver.addr).await.unwrap();
    subscribe(&mut second, &["a"]).await;
    woken(&mut wanted).await;

    // Standby and back before the driver looked: the value did not change, the wake is
    // not lost.
    second.send_event("enter_standby", None).await.unwrap();
    first.send_event("enter_standby", None).await.unwrap();
    first.send_event("exit_standby", None).await.unwrap();
    let response = first.request("get_entity_states", None).await.unwrap();
    assert_eq!(response["code"], 200);
    assert!(wanted.get());
    woken(&mut wanted).await;
    asleep(&mut wanted).await;

    // A value made later does not see the wakes before it.
    asleep(&mut bridge.wanted()).await;

    bridge.remove().await.unwrap();
    assert!(matches!(wanted.woken().await, Err(Error::Stopped)));
}

/// A device with more entities than the queue of a connection holds messages: the queue counts
/// the connection change once.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_large_device_that_becomes_unreachable_keeps_the_remote_connected() {
    let driver = Driver::start().await;
    let bridge = driver.handle.add_device("bridge-1").await.unwrap();
    bridge
        .set_connection(DeviceConnection::Connected)
        .await
        .unwrap();
    let ids: Vec<String> = (0..300).map(|n| format!("light-{n}")).collect();
    for id in &ids {
        add_switch(&bridge, id, SwitchState::On).await;
    }
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();
    let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
    subscribe(&mut remote, &ids).await;

    bridge
        .set_connection(DeviceConnection::Unreachable)
        .await
        .unwrap();
    for _ in 0..ids.len() {
        let (_, state) = next_state(&mut remote).await;
        assert_eq!(state, "UNAVAILABLE");
    }
    let response = remote.request("get_driver_version", None).await.unwrap();
    assert_eq!(response["code"], 200);
}
