//! Capabilities `entity-registry` and `entity-state`.

mod common;

use std::time::Duration;

use common::Driver;
use serde_json::{Value, json};
use ucr_integration::Error;
use ucr_integration::entity::{
    Button, ButtonCommand, CommandError, Entity, EntityHandle, EntityKind, Raw, RawCommand,
    RawUpdate, Switch, SwitchCommand, SwitchFeature, SwitchState,
};
use ucr_integration_testing::RemoteSimulator;

const SILENCE: Duration = Duration::from_millis(100);

/// A handler for entities whose commands the test does not send.
async fn unused<K: EntityKind>(_: EntityHandle<K>, _: K::Command) -> Result<(), CommandError> {
    Ok(())
}

async fn add_switch(driver: &Driver, entity: Entity<Switch>) -> EntityHandle<Switch> {
    let handler = unused::<Switch> as fn(EntityHandle<Switch>, SwitchCommand) -> _;
    driver.handle.add_entity(entity, handler).await.unwrap()
}

async fn subscribe(remote: &mut RemoteSimulator, ids: &[&str]) {
    let response = remote
        .request("subscribe_events", Some(json!({ "entity_ids": ids })))
        .await
        .unwrap();
    assert_eq!(response["code"], 200);
    common::drain(remote).await;
}

/// Waits until the driver knows which entity types the simulated Remote supports: the
/// simulator answers that request while it waits for the response of another one.
async fn settled(remote: &mut RemoteSimulator) {
    for _ in 0..3 {
        remote.request("get_driver_version", None).await.unwrap();
    }
}

fn entity_ids(response: &Value) -> Vec<&str> {
    let list = response["msg_data"]
        .get("available_entities")
        .unwrap_or(&response["msg_data"]);
    let ids = list.as_array().unwrap().iter();
    ids.map(|entity| entity["entity_id"].as_str().unwrap())
        .collect()
}

#[tokio::test]
async fn entities_added_before_and_after_a_remote_connects_are_available() {
    let driver = Driver::start().await;
    let desk = Switch::entity("switch.desk", "Desk lamp")
        .with_features([SwitchFeature::OnOff, SwitchFeature::Toggle])
        .with_area("Office");
    add_switch(&driver, desk).await;
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();
    let handler = unused::<Button> as fn(EntityHandle<Button>, ButtonCommand) -> _;
    driver
        .handle
        .add_entity(Button::entity("button.restart", "Restart"), handler)
        .await
        .unwrap();

    let response = remote
        .request("get_available_entities", None)
        .await
        .unwrap();
    assert_eq!(response["msg"], "available_entities");
    assert_eq!(
        response["msg_data"]["available_entities"],
        json!([
            {
                "entity_id": "button.restart",
                "entity_type": "button",
                "name": { "en": "Restart" },
                "features": ["press"]
            },
            {
                "entity_id": "switch.desk",
                "entity_type": "switch",
                "name": { "en": "Desk lamp" },
                "features": ["on_off", "toggle"],
                "area": "Office"
            }
        ])
    );

    let filter = json!({ "filter": { "entity_type": "button" } });
    let response = remote
        .request("get_available_entities", Some(filter))
        .await
        .unwrap();
    assert_eq!(entity_ids(&response), ["button.restart"]);
    assert_eq!(
        response["msg_data"]["filter"],
        json!({ "entity_type": "button" })
    );
}

#[tokio::test]
async fn an_entity_id_can_be_used_once() {
    let driver = Driver::start().await;
    add_switch(&driver, Switch::entity("switch.desk", "Desk lamp")).await;

    let handler = unused::<Switch> as fn(EntityHandle<Switch>, SwitchCommand) -> _;
    let duplicate = Switch::entity("switch.desk", "Another");
    let error = driver
        .handle
        .add_entity(duplicate, handler)
        .await
        .unwrap_err();
    assert!(
        matches!(&error, Error::DuplicateEntity(id) if id == "switch.desk"),
        "{error}"
    );
    assert!(error.to_string().contains("switch.desk"));

    let empty = Switch::entity("", "No id");
    let error = driver.handle.add_entity(empty, handler).await.unwrap_err();
    assert!(matches!(error, Error::InvalidEntity(_)), "{error}");

    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();
    let response = remote
        .request("get_available_entities", None)
        .await
        .unwrap();
    assert_eq!(
        response["msg_data"]["available_entities"][0]["name"]["en"],
        "Desk lamp"
    );
}

#[tokio::test]
async fn an_entity_type_the_remote_does_not_know_is_not_offered() {
    let driver = Driver::start().await;
    let handler = unused::<Raw> as fn(EntityHandle<Raw>, RawCommand) -> _;
    let unknown = Raw::entity("hologram", "hologram.1", "Hologram");
    driver.handle.add_entity(unknown, handler).await.unwrap();
    add_switch(&driver, Switch::entity("switch.desk", "Desk lamp")).await;

    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();
    settled(&mut remote).await;
    let response = remote
        .request("get_available_entities", None)
        .await
        .unwrap();
    assert_eq!(entity_ids(&response), ["switch.desk"]);

    // A Remote that does not say what it supports is offered everything.
    let mut silent = RemoteSimulator::builder(driver.addr)
        .manual_answers()
        .connect()
        .await
        .unwrap();
    let response = silent
        .request("get_available_entities", None)
        .await
        .unwrap();
    assert_eq!(entity_ids(&response), ["hologram.1", "switch.desk"]);
}

#[tokio::test]
async fn remotes_are_told_when_entities_appear_change_and_disappear() {
    let driver = Driver::start().await;
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();
    settled(&mut remote).await;
    // An older Remote does not understand the events.
    let mut older = RemoteSimulator::builder(driver.addr)
        .manual_answers()
        .connect()
        .await
        .unwrap();

    let desk = add_switch(&driver, Switch::entity("switch.desk", "Desk lamp")).await;
    let event = remote.expect_event("entity_available").await.unwrap();
    assert_eq!(event["cat"], "ENTITY");
    assert_eq!(event["msg_data"]["entity_id"], "switch.desk");
    assert_eq!(event["msg_data"]["entity_type"], "switch");

    desk.update(SwitchState::On).await.unwrap();
    let renamed = Switch::entity("switch.desk", "Desk").with_features([SwitchFeature::Toggle]);
    desk.redefine(renamed).await.unwrap();
    let event = remote.expect_event("entity_available").await.unwrap();
    assert_eq!(event["msg_data"]["name"]["en"], "Desk");
    assert_eq!(event["msg_data"]["features"], json!(["toggle"]));
    // The attributes survive the new definition.
    subscribe(&mut remote, &["switch.desk"]).await;
    let response = remote.request("get_entity_states", None).await.unwrap();
    assert_eq!(
        response["msg_data"][0]["attributes"],
        json!({ "state": "ON" })
    );

    let error = desk
        .redefine(Switch::entity("switch.other", "Other"))
        .await
        .unwrap_err();
    assert!(matches!(error, Error::InvalidEntity(_)), "{error}");

    desk.remove().await.unwrap();
    let event = remote.expect_event("entity_removed").await.unwrap();
    assert_eq!(
        event["msg_data"],
        json!({ "entity_type": "switch", "entity_id": "switch.desk" })
    );
    let command = json!({ "entity_id": "switch.desk", "cmd_id": "on" });
    let response = remote
        .request("entity_command", Some(command))
        .await
        .unwrap();
    assert_eq!(response["code"], 404);

    // Gone is gone: removing again is fine, the other calls say so or do nothing.
    desk.remove().await.unwrap();
    desk.update(SwitchState::Off).await.unwrap();
    let error = desk
        .redefine(Switch::entity("switch.desk", "Desk"))
        .await
        .unwrap_err();
    assert!(
        matches!(&error, Error::UnknownEntity(id) if id == "switch.desk"),
        "{error}"
    );

    for msg in [
        "get_version",
        "get_supported_entity_types",
        "get_localization_cfg",
    ] {
        assert_eq!(older.next_message().await.unwrap()["msg"], msg);
    }
    older.expect_silence(SILENCE).await.unwrap();
    let response = older.request("get_available_entities", None).await.unwrap();
    assert!(entity_ids(&response).is_empty());
}

#[tokio::test]
async fn entities_changed_during_standby_are_told_afterwards() {
    let driver = Driver::start().await;
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();
    settled(&mut remote).await;
    common::enter_standby(&mut remote).await;

    add_switch(&driver, Switch::entity("switch.desk", "Desk lamp")).await;
    remote.expect_silence(SILENCE).await.unwrap();

    remote.send_event("exit_standby", None).await.unwrap();
    let event = remote.expect_event("entity_available").await.unwrap();
    assert_eq!(event["msg_data"]["entity_id"], "switch.desk");
}

#[tokio::test]
async fn state_reported_before_a_remote_connects_is_kept() {
    let driver = Driver::start().await;
    let desk = add_switch(&driver, Switch::entity("switch.desk", "Desk lamp")).await;
    desk.update(SwitchState::On).await.unwrap();

    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();
    subscribe(&mut remote, &["switch.desk"]).await;
    let response = remote.request("get_entity_states", None).await.unwrap();
    assert_eq!(response["msg"], "entity_states");
    assert_eq!(
        response["msg_data"],
        json!([{
            "entity_type": "switch",
            "entity_id": "switch.desk",
            "attributes": { "state": "ON" }
        }])
    );
}

#[tokio::test]
async fn remotes_receive_changes_of_the_entities_they_subscribed_to() {
    let driver = Driver::start().await;
    let a = add_switch(&driver, Switch::entity("a", "A")).await;
    let b = add_switch(&driver, Switch::entity("b", "B")).await;
    let mut first = RemoteSimulator::connect(driver.addr).await.unwrap();
    let mut second = RemoteSimulator::connect(driver.addr).await.unwrap();
    subscribe(&mut first, &["a"]).await;
    subscribe(&mut second, &["b"]).await;

    a.update(SwitchState::On).await.unwrap();
    let event = first.expect_event("entity_change").await.unwrap();
    assert_eq!(event["cat"], "ENTITY");
    assert_eq!(
        event["msg_data"],
        json!({ "entity_type": "switch", "entity_id": "a", "attributes": { "state": "ON" } })
    );
    second.expect_silence(SILENCE).await.unwrap();

    // The same value again changes nothing.
    a.update(SwitchState::On).await.unwrap();
    b.update(SwitchState::Off).await.unwrap();
    let event = second.expect_event("entity_change").await.unwrap();
    assert_eq!(event["msg_data"]["entity_id"], "b");
    first.expect_silence(SILENCE).await.unwrap();

    let response = first.request("get_entity_states", None).await.unwrap();
    assert_eq!(entity_ids(&response), ["a"]);

    let unsubscribe = json!({ "entity_ids": ["a"] });
    let response = first
        .request("unsubscribe_events", Some(unsubscribe))
        .await
        .unwrap();
    assert_eq!(response["code"], 200);
    a.update(SwitchState::Off).await.unwrap();
    first.expect_silence(SILENCE).await.unwrap();
}

#[tokio::test]
async fn only_changed_attributes_are_sent() {
    let driver = Driver::start().await;
    let handler = unused::<Raw> as fn(EntityHandle<Raw>, RawCommand) -> _;
    let sensor = Raw::entity("sensor", "sensor.t", "Temperature")
        .with_attributes(RawUpdate::new().set("state", "ON").set("value", 20));
    let sensor = driver.handle.add_entity(sensor, handler).await.unwrap();
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();
    subscribe(&mut remote, &[]).await;

    let update = RawUpdate::new().set("state", "ON").set("value", 21);
    sensor.update(update).await.unwrap();
    let event = remote.expect_event("entity_change").await.unwrap();
    assert_eq!(event["msg_data"]["attributes"], json!({ "value": 21 }));
}

#[tokio::test]
async fn a_subscription_applies_to_an_entity_that_is_added_later() {
    let driver = Driver::start().await;
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();
    subscribe(&mut remote, &["switch.later"]).await;

    let later = Switch::entity("switch.later", "Later").with_attributes(SwitchState::Off);
    let later = add_switch(&driver, later).await;
    let event = remote.expect_event("entity_change").await.unwrap();
    assert_eq!(event["msg_data"]["attributes"], json!({ "state": "OFF" }));

    later.update(SwitchState::On).await.unwrap();
    let event = remote.expect_event("entity_change").await.unwrap();
    assert_eq!(event["msg_data"]["attributes"], json!({ "state": "ON" }));
}

#[tokio::test]
async fn changes_during_standby_are_sent_afterwards() {
    let driver = Driver::start().await;
    let desk = add_switch(&driver, Switch::entity("switch.desk", "Desk lamp")).await;
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();
    subscribe(&mut remote, &["switch.desk"]).await;
    common::enter_standby(&mut remote).await;

    desk.update(SwitchState::On).await.unwrap();
    desk.update(SwitchState::Off).await.unwrap();
    remote.expect_silence(SILENCE).await.unwrap();

    remote.send_event("exit_standby", None).await.unwrap();
    let event = remote.expect_event("entity_change").await.unwrap();
    assert_eq!(event["msg_data"]["attributes"], json!({ "state": "OFF" }));
    remote.expect_event("device_state").await.unwrap();
    remote.expect_silence(SILENCE).await.unwrap();
}

/// More changes than the queue of a connection holds messages: the queue counts the end of
/// standby once.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn many_changes_during_standby_reach_a_remote_that_reads() {
    let driver = Driver::start().await;
    let ids: Vec<String> = (0..300).map(|n| format!("switch.{n}")).collect();
    let mut entities = Vec::new();
    for id in &ids {
        entities.push(
            add_switch(
                &driver,
                Switch::entity(id, id.as_str()).with_attributes(SwitchState::Off),
            )
            .await,
        );
    }
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();
    let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
    subscribe(&mut remote, &ids).await;
    common::enter_standby(&mut remote).await;
    for entity in &entities {
        entity.update(SwitchState::On).await.unwrap();
    }

    remote.send_event("exit_standby", None).await.unwrap();
    for _ in 0..ids.len() {
        remote.expect_event("entity_change").await.unwrap();
    }
    let response = remote.request("get_driver_version", None).await.unwrap();
    assert_eq!(response["code"], 200);
}

#[tokio::test]
async fn a_request_ends_the_standby() {
    let driver = Driver::start().await;
    let desk = add_switch(&driver, Switch::entity("switch.desk", "Desk lamp")).await;
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();
    subscribe(&mut remote, &["switch.desk"]).await;
    common::enter_standby(&mut remote).await;
    desk.update(SwitchState::On).await.unwrap();
    remote.expect_silence(SILENCE).await.unwrap();

    // Awake without `exit_standby`: the Remote also gets what it missed.
    let response = remote.request("get_driver_version", None).await.unwrap();
    assert_eq!(response["code"], 200);
    let event = remote.expect_event("entity_change").await.unwrap();
    assert_eq!(event["msg_data"]["attributes"], json!({ "state": "ON" }));

    desk.update(SwitchState::Off).await.unwrap();
    let event = remote.expect_event("entity_change").await.unwrap();
    assert_eq!(event["msg_data"]["attributes"], json!({ "state": "OFF" }));
}

#[tokio::test]
async fn subscribing_sends_the_current_state() {
    let driver = Driver::start().await;
    let desk = Switch::entity("switch.desk", "Desk lamp").with_attributes(SwitchState::On);
    add_switch(&driver, desk).await;
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();
    // Before the Remote read the states, their response brings them.
    let states = remote.request("get_entity_states", None).await.unwrap();
    assert_eq!(states["msg_data"], json!([]));

    let ids = json!({ "entity_ids": ["switch.desk"] });
    let response = remote
        .request("subscribe_events", Some(ids.clone()))
        .await
        .unwrap();
    assert_eq!(response["code"], 200);
    let event = remote.expect_event("entity_change").await.unwrap();
    assert_eq!(event["msg_data"]["entity_id"], "switch.desk");
    assert_eq!(event["msg_data"]["attributes"], json!({ "state": "ON" }));

    // Subscribed already: nothing again.
    remote.request("subscribe_events", Some(ids)).await.unwrap();
    remote.expect_silence(SILENCE).await.unwrap();

    // The state once more, a little later: the Remote stores an entity it has just configured
    // only after the response, and drops what arrives before.
    let event = remote.expect_event("entity_change").await.unwrap();
    assert_eq!(event["msg_data"]["entity_id"], "switch.desk");
    assert_eq!(event["msg_data"]["attributes"], json!({ "state": "ON" }));
    remote
        .expect_silence(Duration::from_millis(1500))
        .await
        .unwrap();
}
