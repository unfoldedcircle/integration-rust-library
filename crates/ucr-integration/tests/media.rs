//! Capability `media-player`.

mod common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::Driver;
use serde_json::{Value, json};
use tokio::sync::Notify;
use ucr_integration::entity::{
    CommandError, CommandHandler, EntityHandle, MediaPlayer, MediaPlayerCommand,
    MediaPlayerFeature, MediaPlayerState, MediaPlayerUpdate,
};
use ucr_integration::media::{
    BrowseRequest, BrowseResult, MediaBrowser, MediaItem, SearchRequest, SearchResult,
};
use ucr_integration_testing::RemoteSimulator;

const ALBUMS: [&str; 3] = ["Kind of Blue", "Blue Train", "Moanin'"];

/// A player with a small library. Browsing the id `wait` blocks until the test releases it.
#[derive(Clone, Default)]
struct Player {
    commands: Arc<Mutex<Vec<MediaPlayerCommand>>>,
    release: Arc<Notify>,
}

impl CommandHandler<MediaPlayer> for Player {
    async fn command(
        &self,
        player: &EntityHandle<MediaPlayer>,
        command: MediaPlayerCommand,
    ) -> Result<(), CommandError> {
        if let MediaPlayerCommand::Volume(volume) = command {
            player
                .update(MediaPlayerUpdate::new().volume(volume))
                .await
                .ok();
        }
        if matches!(&command, MediaPlayerCommand::Simple(name) if name != "ZONE2_ON") {
            return Err(CommandError::NotImplemented("no such command".into()));
        }
        self.commands.lock().unwrap().push(command);
        Ok(())
    }
}

impl MediaBrowser for Player {
    async fn browse(&self, request: BrowseRequest) -> Result<BrowseResult, CommandError> {
        match request.media_id.as_deref() {
            None => {
                let page = ALBUMS.iter().enumerate().skip(request.paging.offset());
                let albums = page.take(request.paging.limit as usize).map(|(n, title)| {
                    MediaItem::new(format!("album-{n}"), *title)
                        .media_class("album")
                        .playable()
                });
                let root = MediaItem::new("root", "Albums")
                    .media_class("directory")
                    .items(albums);
                Ok(BrowseResult::new(root).total(ALBUMS.len() as u32))
            }
            Some("wait") => {
                self.release.notified().await;
                Ok(BrowseResult::new(MediaItem::new("wait", "Waited")))
            }
            Some("panic") => panic!("the browser panics"),
            Some(id) => Err(CommandError::NotFound(format!("no media {id}"))),
        }
    }

    async fn search(&self, request: SearchRequest) -> Result<SearchResult, CommandError> {
        let query = request.query.to_lowercase();
        let found = ALBUMS
            .iter()
            .filter(|title| title.to_lowercase().contains(&query));
        let items: Vec<_> = found.map(|title| MediaItem::new(*title, *title)).collect();
        let total = items.len() as u32;
        Ok(SearchResult::new(items).total(total))
    }
}

async fn driver_with_player(timeout: Duration) -> (Driver, Player) {
    let driver = Driver::start_with(|builder| builder.command_timeout(timeout)).await;
    let player = Player::default();
    let entity = MediaPlayer::entity("mp.living", "Living room")
        .with_features([MediaPlayerFeature::Volume, MediaPlayerFeature::BrowseMedia])
        .with_simple_commands(["ZONE2_ON"])
        .with_attributes(MediaPlayerState::On);
    driver
        .handle
        .add_media_player(entity, player.clone())
        .await
        .unwrap();
    (driver, player)
}

fn command(cmd_id: &str, params: Value) -> Option<Value> {
    Some(json!({ "entity_id": "mp.living", "cmd_id": cmd_id, "params": params }))
}

fn browse(data: Value) -> Option<Value> {
    let mut request = json!({ "entity_id": "mp.living" });
    request
        .as_object_mut()
        .unwrap()
        .extend(data.as_object().unwrap().clone());
    Some(request)
}

#[tokio::test]
async fn commands_arrive_typed_and_simple_commands_by_name() {
    let (driver, player) = driver_with_player(Duration::from_secs(10)).await;
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();
    remote.request("subscribe_events", None).await.unwrap();
    common::drain(&mut remote).await;

    let response = remote
        .request("entity_command", command("volume", json!({ "volume": 35 })))
        .await
        .unwrap();
    assert_eq!(response["code"], 200);
    let event = remote.expect_event("entity_change").await.unwrap();
    assert_eq!(event["msg_data"]["attributes"], json!({ "volume": 35 }));

    let response = remote
        .request(
            "entity_command",
            command("volume", json!({ "volume": 150 })),
        )
        .await
        .unwrap();
    assert_eq!(response["code"], 400);

    let response = remote
        .request("entity_command", command("ZONE2_ON", json!({})))
        .await
        .unwrap();
    assert_eq!(response["code"], 200);
    let response = remote
        .request("entity_command", command("ZONE9_ON", json!({})))
        .await
        .unwrap();
    assert_eq!(response["code"], 501);

    assert_eq!(
        *player.commands.lock().unwrap(),
        [
            MediaPlayerCommand::Volume(35),
            MediaPlayerCommand::Simple("ZONE2_ON".into())
        ]
    );
}

#[tokio::test]
async fn a_remote_browses_and_searches_the_media() {
    let (driver, _) = driver_with_player(Duration::from_secs(10)).await;
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();

    let response = remote
        .request("browse_media", browse(json!({})))
        .await
        .unwrap();
    assert_eq!(response["msg"], "media_browse");
    assert_eq!(response["code"], 200);
    assert_eq!(
        response["msg_data"],
        json!({
            "media": {
                "media_id": "root", "title": "Albums", "media_class": "directory",
                "items": [
                    { "media_id": "album-0", "title": "Kind of Blue", "media_class": "album", "can_play": true },
                    { "media_id": "album-1", "title": "Blue Train", "media_class": "album", "can_play": true },
                    { "media_id": "album-2", "title": "Moanin'", "media_class": "album", "can_play": true }
                ]
            },
            "pagination": { "page": 1, "limit": 3, "count": 3 }
        })
    );

    // The second page of two.
    let page = browse(json!({ "paging": { "page": 2, "limit": 2 } }));
    let response = remote.request("browse_media", page).await.unwrap();
    assert_eq!(
        response["msg_data"]["media"]["items"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        response["msg_data"]["pagination"],
        json!({ "page": 2, "limit": 1, "count": 3 })
    );

    let search = browse(json!({ "query": "blue" }));
    let response = remote.request("search_media", search).await.unwrap();
    assert_eq!(response["msg"], "media_search");
    let titles: Vec<_> = response["msg_data"]["media"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| &i["title"])
        .collect();
    assert_eq!(titles, ["Kind of Blue", "Blue Train"]);
    assert_eq!(response["msg_data"]["pagination"]["count"], 2);
}

#[tokio::test]
async fn browsing_fails_cleanly() {
    let (driver, _) = driver_with_player(Duration::from_millis(150)).await;
    // A player without a browser.
    let plain = MediaPlayer::entity("mp.plain", "Plain");
    driver
        .handle
        .add_entity(plain, Player::default())
        .await
        .unwrap();
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();

    let cases = [
        (json!({ "entity_id": "mp.nothing" }), 404),
        (json!({ "entity_id": "mp.plain" }), 501),
        (json!({}), 400),
        (
            json!({ "entity_id": "mp.living", "paging": { "page": 0 } }),
            400,
        ),
        (
            json!({ "entity_id": "mp.living", "media_id": "unknown" }),
            404,
        ),
        (
            json!({ "entity_id": "mp.living", "media_id": "panic" }),
            500,
        ),
        // Nobody releases it: the command timeout ends it.
        (json!({ "entity_id": "mp.living", "media_id": "wait" }), 408),
    ];
    for (data, code) in cases {
        let response = remote
            .request("browse_media", Some(data.clone()))
            .await
            .unwrap();
        assert_eq!(response["msg"], "result", "{data}");
        assert_eq!(response["code"], code, "{data}");
    }
}

#[tokio::test]
async fn browsing_holds_up_nothing_and_is_bounded() {
    let (driver, player) = driver_with_player(Duration::from_secs(10)).await;
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();

    let mut waiting = Vec::new();
    for _ in 0..16 {
        let request = browse(json!({ "media_id": "wait" }));
        waiting.push(remote.send_request("browse_media", request).await.unwrap());
    }
    // Other requests and commands are served while the browsers run.
    let response = remote
        .request("entity_command", command("volume", json!({ "volume": 20 })))
        .await
        .unwrap();
    assert_eq!(response["code"], 200);
    // The 17th request is refused at once.
    let response = remote
        .request("browse_media", browse(json!({})))
        .await
        .unwrap();
    assert_eq!(response["code"], 503);

    for _ in 0..16 {
        player.release.notify_one();
    }
    let mut answered = Vec::new();
    for _ in 0..16 {
        let response = remote.next_message().await.unwrap();
        assert_eq!(response["msg"], "media_browse");
        answered.push(response["req_id"].as_u64().unwrap() as u32);
    }
    answered.sort_unstable();
    assert_eq!(answered, waiting);
    // There is room again.
    let response = remote
        .request("browse_media", browse(json!({})))
        .await
        .unwrap();
    assert_eq!(response["code"], 200);
}

#[tokio::test]
async fn the_position_is_sent_as_reported_with_its_time() {
    let driver = Driver::start().await;
    let entity = MediaPlayer::entity("mp.living", "Living room");
    let handler = Player::default();
    let player = driver.handle.add_entity(entity, handler).await.unwrap();
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();
    remote.request("get_entity_states", None).await.unwrap();
    let ids = json!({ "entity_ids": ["mp.living"] });
    remote.request("subscribe_events", Some(ids)).await.unwrap();
    common::drain(&mut remote).await;

    let playing = MediaPlayerUpdate::new()
        .state(MediaPlayerState::Playing)
        .duration(300)
        .position(100)
        .position_updated_at("2026-12-11T10:00:00.000Z");
    player.update(playing).await.unwrap();
    remote.expect_event("entity_change").await.unwrap();

    // A Remote that asks later gets what the driver reported.
    tokio::time::sleep(Duration::from_millis(1100)).await;
    let response = remote.request("get_entity_states", None).await.unwrap();
    let attributes = &response["msg_data"][0]["attributes"];
    assert_eq!(attributes["media_position"], 100);
    assert_eq!(
        attributes["media_position_updated_at"],
        "2026-12-11T10:00:00.000Z"
    );

    // A new position without a time gets the time the library received it.
    player
        .update(MediaPlayerUpdate::new().position(0))
        .await
        .unwrap();
    let change = remote.expect_event("entity_change").await.unwrap();
    let attributes = &change["msg_data"]["attributes"];
    assert_eq!(attributes["media_position"], 0);
    let updated_at = attributes["media_position_updated_at"].as_str().unwrap();
    assert!(
        updated_at.starts_with("20") && updated_at.ends_with('Z') && updated_at.len() == 24,
        "{updated_at}"
    );

    // A new time alone is sent with its position.
    let later = MediaPlayerUpdate::new()
        .position(0)
        .position_updated_at("2026-12-11T10:00:05.000Z");
    player.update(later).await.unwrap();
    let change = remote.expect_event("entity_change").await.unwrap();
    assert_eq!(
        change["msg_data"]["attributes"],
        json!({ "media_position": 0, "media_position_updated_at": "2026-12-11T10:00:05.000Z" })
    );
}
