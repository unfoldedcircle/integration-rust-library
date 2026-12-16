//! Capability `entity-kinds`, with a light and a sensor through the simulator. Every kind is
//! covered by the unit tests next to it.

mod common;

use std::sync::{Arc, Mutex};

use common::Driver;
use serde_json::{Value, json};
use ucr_integration::Error;
use ucr_integration::entity::ui::{ButtonMapping, Item, Page, PhysicalButton, UserInterface};
use ucr_integration::entity::{
    CommandError, EntityHandle, Light, LightCommand, LightFeature, LightState, LightUpdate,
    NoCommands, Sensor, SensorDeviceClass, SensorState, SensorUpdate,
};
use ucr_integration::entity::{
    GroupMember, MediaPlayer, MediaPlayerCommand, MediaPlayerFeature, MediaPlayerUpdate,
};
use ucr_integration::entity::{Remote, RemoteCommand};
use ucr_integration::entity::{Webview, WebviewAuth, WebviewState};
use ucr_integration_testing::RemoteSimulator;

fn command(entity_id: &str, cmd_id: &str, params: Value) -> Option<Value> {
    Some(json!({ "entity_id": entity_id, "cmd_id": cmd_id, "params": params }))
}

#[tokio::test]
async fn a_light_and_a_sensor() {
    let driver = Driver::start().await;
    let commands = Arc::new(Mutex::new(Vec::new()));
    let seen = commands.clone();
    let light = Light::entity("light.desk", "Desk lamp")
        .with_features([LightFeature::OnOff, LightFeature::Dim])
        .with_attributes(LightState::Off);
    let handler = move |light: EntityHandle<Light>, command: LightCommand| {
        let seen = seen.clone();
        async move {
            seen.lock().unwrap().push(command);
            if let LightCommand::On { brightness, .. } = command {
                let mut update = LightUpdate::new().state(LightState::On);
                if let Some(brightness) = brightness {
                    update = update.brightness(brightness);
                }
                light.update(update).await.ok();
            }
            Ok::<(), CommandError>(())
        }
    };
    driver.handle.add_entity(light, handler).await.unwrap();

    let sensor = Sensor::entity("sensor.outside", "Outside")
        .with_device_class(SensorDeviceClass::Temperature)
        .with_attributes(SensorUpdate::new().state(SensorState::On).value(21.5));
    let sensor = driver.handle.add_entity(sensor, NoCommands).await.unwrap();

    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();
    remote.request("subscribe_events", None).await.unwrap();
    common::drain(&mut remote).await;

    // The definitions.
    let response = remote
        .request("get_available_entities", None)
        .await
        .unwrap();
    assert_eq!(
        response["msg_data"]["available_entities"],
        json!([
            {
                "entity_id": "light.desk",
                "entity_type": "light",
                "name": { "en": "Desk lamp" },
                "features": ["on_off", "dim"]
            },
            {
                "entity_id": "sensor.outside",
                "entity_type": "sensor",
                "device_class": "temperature",
                "name": { "en": "Outside" },
                "features": []
            }
        ])
    );

    // A command with a parameter arrives typed, and the update goes back.
    let on = command("light.desk", "on", json!({ "brightness": 128 }));
    let response = remote.request("entity_command", on).await.unwrap();
    assert_eq!(response["code"], 200);
    assert!(matches!(
        commands.lock().unwrap()[..],
        [LightCommand::On {
            brightness: Some(128),
            hue: None,
            ..
        }]
    ));
    let event = remote.expect_event("entity_change").await.unwrap();
    assert_eq!(
        event["msg_data"]["attributes"],
        json!({ "state": "ON", "brightness": 128 })
    );

    // An invalid parameter is answered by the library.
    let too_bright = command("light.desk", "on", json!({ "brightness": 300 }));
    let response = remote.request("entity_command", too_bright).await.unwrap();
    assert_eq!(response["code"], 400);
    assert_eq!(
        response["msg_data"]["message"],
        "bad request: invalid parameter: brightness"
    );
    assert_eq!(commands.lock().unwrap().len(), 1);

    // A sensor has no commands, and reports its value.
    let response = remote
        .request("entity_command", command("sensor.outside", "on", json!({})))
        .await
        .unwrap();
    assert_eq!(response["code"], 501);
    sensor.update(SensorUpdate::new().no_value()).await.unwrap();
    let event = remote.expect_event("entity_change").await.unwrap();
    assert_eq!(event["msg_data"]["attributes"], json!({ "value": null }));
}

#[tokio::test]
async fn a_media_player_reports_its_group_and_gets_the_group_commands() {
    let driver = Driver::start().await;
    let commands = Arc::new(Mutex::new(Vec::new()));
    let seen = commands.clone();
    let player = MediaPlayer::entity("media_player.living_room", "Living room")
        .with_features([MediaPlayerFeature::Grouping])
        .with_attributes(
            MediaPlayerUpdate::new()
                .group_members([])
                .group_candidates([GroupMember::new("media_player.kitchen").with_name("Kitchen")]),
        );
    let handler = move |player: EntityHandle<MediaPlayer>, command: MediaPlayerCommand| {
        let seen = seen.clone();
        async move {
            seen.lock().unwrap().push(command.clone());
            if let MediaPlayerCommand::Join { members, .. } = command {
                let group = std::iter::once(
                    GroupMember::new("media_player.living_room").with_name("Living room"),
                )
                .chain(members.into_iter().map(GroupMember::new));
                let update = MediaPlayerUpdate::new().group_members(group);
                player.update(update).await.ok();
            }
            Ok::<(), CommandError>(())
        }
    };
    driver.handle.add_entity(player, handler).await.unwrap();

    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();
    remote.request("subscribe_events", None).await.unwrap();
    common::drain(&mut remote).await;

    // The feature and the group attributes are part of the definition.
    let response = remote
        .request("get_available_entities", None)
        .await
        .unwrap();
    let entity = &response["msg_data"]["available_entities"][0];
    assert_eq!(entity["features"], json!(["grouping"]));

    // A player the Remote has not configured can be joined; the group comes back.
    let join = command(
        "media_player.living_room",
        "join",
        json!({ "group_members": ["media_player.kitchen"] }),
    );
    let response = remote.request("entity_command", join).await.unwrap();
    assert_eq!(response["code"], 200);
    let event = remote.expect_event("entity_change").await.unwrap();
    assert_eq!(
        event["msg_data"]["attributes"],
        json!({ "group_members": [
            { "entity_id": "media_player.living_room", "name": "Living room" },
            { "entity_id": "media_player.kitchen" }
        ]})
    );

    // `unjoin` is two commands: with and without members.
    let remove = command(
        "media_player.living_room",
        "unjoin",
        json!({ "group_members": ["media_player.kitchen"] }),
    );
    let response = remote.request("entity_command", remove).await.unwrap();
    assert_eq!(response["code"], 200);
    let leave = command("media_player.living_room", "unjoin", json!({}));
    let response = remote.request("entity_command", leave).await.unwrap();
    assert_eq!(response["code"], 200);
    assert!(matches!(
        &commands.lock().unwrap()[..],
        [
            MediaPlayerCommand::Join { .. },
            MediaPlayerCommand::UnjoinMembers { .. },
            MediaPlayerCommand::Unjoin
        ]
    ));

    // A member list of the wrong type is answered by the library.
    let text = command(
        "media_player.living_room",
        "join",
        json!({ "group_members": "media_player.kitchen" }),
    );
    let response = remote.request("entity_command", text).await.unwrap();
    assert_eq!(response["code"], 400);
    assert_eq!(commands.lock().unwrap().len(), 3);
}

#[tokio::test]
async fn a_remote_entity_proposes_buttons_and_pages_that_were_checked() {
    let driver = Driver::start().await;
    let handler = |_: EntityHandle<Remote>, _: RemoteCommand| async { Ok::<(), CommandError>(()) };
    let projector = |page: Page| {
        Remote::entity("remote.projector", "Projector")
            .with_simple_commands(["MENU"])
            .with_button_mapping([ButtonMapping::new(PhysicalButton::Menu).short_press("MENU")])
            .with_user_interface(UserInterface::new().page(page))
    };

    let outside = Page::new("main", "Main").item(Item::text("Menu").command("MENU").at(4, 0));
    let error = driver.handle.add_entity(projector(outside), handler).await;
    let Err(Error::InvalidEntity(problem)) = error else {
        panic!("the item is outside the grid");
    };
    assert_eq!(
        problem,
        "user interface: page `main`: item 1 at (4, 0) with the size 1 x 1 is outside the 4 x 6 grid"
    );

    let page = Page::new("main", "Main").item(Item::text("Menu").command("MENU").at(3, 0));
    let entity = driver.handle.add_entity(projector(page), handler).await;
    let entity = entity.unwrap();
    let unknown = Page::new("main", "Main").item(Item::text("Guide").command("GUIDE"));
    let error = entity.redefine(projector(unknown)).await;
    assert!(matches!(error, Err(Error::InvalidEntity(_))));

    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();
    let response = remote
        .request("get_available_entities", None)
        .await
        .unwrap();
    let options = &response["msg_data"]["available_entities"][0]["options"];
    assert_eq!(
        options["button_mapping"],
        json!([{ "button": "MENU", "short_press": { "cmd_id": "MENU" } }])
    );
    assert_eq!(
        options["user_interface"]["pages"][0]["items"],
        json!([{
            "type": "text",
            "text": "Menu",
            "command": { "cmd_id": "MENU" },
            "location": { "x": 3, "y": 0 }
        }])
    );
}

#[tokio::test]
async fn a_web_view_is_defined_checked_and_redefined() {
    let driver = Driver::start().await;
    let dashboard = |token: &str| {
        Webview::entity("dashboard", "Dashboard", "https://hub.local/energy")
            .with_auth(WebviewAuth::bearer(token))
            .with_zoom(70)
    };

    // A page a Remote would ignore without a word.
    let insecure = Webview::entity("dashboard", "Dashboard", "https://admin:pw@hub.local/");
    let error = driver.handle.add_entity(insecure, NoCommands).await;
    let Err(Error::InvalidEntity(problem)) = error else {
        panic!("the URL has a user name");
    };
    assert!(problem.starts_with("options.url: "), "{problem}");

    let entity = driver
        .handle
        .add_entity(dashboard("first-token"), NoCommands)
        .await
        .unwrap();
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();
    let available = remote
        .request("get_available_entities", None)
        .await
        .unwrap();
    let definition = &available["msg_data"]["available_entities"][0];
    assert_eq!(definition["entity_type"], "webview");
    assert_eq!(
        definition["options"],
        json!({
            "url": "https://hub.local/energy",
            "auth": { "type": "bearer", "token": "first-token" },
            "zoom": 70
        })
    );

    // The token was renewed: the Remote gets the new definition. It is only told once the
    // driver knows which entity types it supports; the simulator answers that request while
    // it waits for the response of another one.
    for _ in 0..3 {
        remote.request("get_driver_version", None).await.unwrap();
    }
    entity.redefine(dashboard("second-token")).await.unwrap();
    let event = remote.expect_event("entity_available").await.unwrap();
    assert_eq!(
        event["msg_data"]["options"]["auth"]["token"],
        "second-token"
    );
    let error = entity
        .redefine(dashboard("second-token").with_zoom(10))
        .await;
    assert!(
        matches!(error, Err(Error::InvalidEntity(problem)) if problem.starts_with("options.zoom"))
    );

    // The web server of the page is down.
    let ids = json!({ "entity_ids": ["dashboard"] });
    remote.request("subscribe_events", Some(ids)).await.unwrap();
    common::drain(&mut remote).await;
    entity.update(WebviewState::Unavailable).await.unwrap();
    let change = remote.expect_event("entity_change").await.unwrap();
    assert_eq!(
        change["msg_data"]["attributes"],
        json!({ "state": "UNAVAILABLE" })
    );
}

#[tokio::test]
async fn definitions_follow_the_documented_rules() {
    use ucr_integration::entity::{
        CommandError, EntityHandle, Light, LightCommand, Number, NumberCommand, NumberUpdate,
    };
    let light = |_: EntityHandle<Light>, _: LightCommand| async { Ok::<(), CommandError>(()) };
    let numbers = |_: EntityHandle<Number>, _: NumberCommand| async { Ok::<(), CommandError>(()) };

    let driver = Driver::start().await;
    fn invalid<T>(added: Result<T, Error>) -> String {
        match added {
            Err(Error::InvalidEntity(problem)) => problem,
            Err(other) => panic!("another error: {other}"),
            Ok(_) => panic!("added"),
        }
    }
    let steps = Light::entity("light", "Light").with_color_temperature_steps(1);
    let problem = invalid(driver.handle.add_entity(steps, light).await);
    assert!(problem.contains("color_temperature_steps"), "{problem}");
    let range = Number::entity("number", "Number").with_range(Some(f64::NAN), None);
    let problem = invalid(driver.handle.add_entity(range, numbers).await);
    assert!(problem.contains("options.min"), "{problem}");

    // A value that is not a number is left out of an update, not sent as `null`.
    let number = Number::entity("number", "Number").with_range(Some(0.0), None);
    let number = driver.handle.add_entity(number, numbers).await.unwrap();
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();
    remote.request("subscribe_events", None).await.unwrap();
    common::drain(&mut remote).await;
    number
        .update(NumberUpdate::new().value(f64::NAN))
        .await
        .unwrap();
    number.update(NumberUpdate::new().value(2.0)).await.unwrap();
    let change = remote.expect_event("entity_change").await.unwrap();
    assert_eq!(change["msg_data"]["attributes"], json!({ "value": 2.0 }));
}
