//! The messages of a driver against the schemas of the Integration API.
//!
//! A driver that uses every part of the library talks to a simulated Remote, and each
//! message it sends is checked against the schema of that message in the AsyncAPI
//! specification of the Integration API. At the end the test checks that every kind of
//! message the library sends was seen.
//!
//! The specification is not part of this repository. The test reads it, converted to JSON
//! by `tools/integration-api-schema.py`, from the file the environment variable
//! `UC_INTEGRATION_API_SCHEMA` names. Without the variable the test does nothing, except
//! in CI, where it fails. The version of the specification must be the one the library
//! implements, [`ucr_integration::INTEGRATION_API_VERSION`], apart from a pre-release suffix
//! such as `-beta`.

mod common;

use std::collections::{BTreeSet, HashMap};
use std::time::Duration;

use serde_json::{Value, json};
use tokio::sync::oneshot;
use ucr_integration::entity::ui::{ButtonMapping, Item, Page, PhysicalButton, UserInterface};
use ucr_integration::entity::{
    Button, Climate, ClimateFeature, CommandError, CommandHandler, Cover, Entity, EntityHandle,
    EntityKind, IrEmitter, Light, LightFeature, LightState, LightUpdate, MediaPlayer,
    MediaPlayerFeature, MediaPlayerState, MediaPlayerUpdate, NoCommands, Number, Remote, Select,
    SelectState, SelectUpdate, Sensor, SensorDeviceClass, SensorState, SensorUpdate, Switch,
    SwitchState, VoiceAssistant, VoiceAssistantFeature, VoiceAssistantState, Webview, WebviewAuth,
    WebviewCookie, WebviewFunction, WebviewState,
};
use ucr_integration::media::{
    BrowseRequest, BrowseResult, MediaBrowser, MediaItem, SearchRequest, SearchResult,
};
use ucr_integration::setup::{Confirmation, Field, Form, SetupContext, SetupError};
use ucr_integration::voice::{AudioConfig, SampleFormat, VoiceError, VoiceSession};
use ucr_integration::{
    Developer, DeviceState, DriverMetadata, INTEGRATION_API_VERSION, Integration,
    IntegrationHandle, Text,
};
use ucr_integration_testing::RemoteSimulator;

const TOKEN: &str = "s3cret-token";
const SCHEMA_VARIABLE: &str = "UC_INTEGRATION_API_SCHEMA";

/// The message types a driver sends, as the specification names them, that the library
/// uses.
const SENT: [&str; 18] = [
    "auth_required",
    "authentication",
    "result",
    "driver_version",
    "driver_metadata",
    "device_state",
    "driver_setup_change",
    "entity_states",
    "available_entities",
    "media_browse",
    "media_search",
    "entity_change",
    "entity_available",
    "entity_removed",
    "assistant_event",
    "get_version",
    "get_supported_entity_types",
    "get_localization_cfg",
];

/// Where the specification contradicts itself, so that no message can match: the message,
/// the place in it, and why.
const SPECIFICATION_DEFECTS: [(&str, &str, &str); 1] = [(
    "entity_states",
    "/msg_data",
    "the common response schema says an object, the schema of the message an array",
)];

/// The schemas of the messages, and what was checked with them.
struct Contract {
    /// The `components` of the specification.
    components: Value,
    validators: HashMap<String, jsonschema::Validator>,
    seen: BTreeSet<String>,
    problems: Vec<String>,
}

impl Contract {
    /// The contract of the specification the environment names, if it does.
    fn load() -> Option<Self> {
        let path = std::env::var_os(SCHEMA_VARIABLE)?;
        let text = std::fs::read_to_string(&path).expect("the schema file can be read");
        let mut specification: Value = serde_json::from_str(&text).expect("the schema is JSON");
        let mut problems = Vec::new();
        // `0.20.0-beta` in the specification is the version `0.20.0` of the library.
        let version = specification["info"]["version"]
            .as_str()
            .unwrap_or_default();
        let release = version.split('-').next().unwrap_or_default();
        if release != INTEGRATION_API_VERSION {
            problems.push(format!(
                "the specification has the version `{version}`, the library implements \
                 `{INTEGRATION_API_VERSION}`"
            ));
        }
        Some(Self {
            components: specification["components"].take(),
            validators: HashMap::new(),
            seen: BTreeSet::new(),
            problems,
        })
    }

    /// Checks a message of the driver and notes what is wrong with it.
    fn check(&mut self, message: &Value) {
        let name = message["msg"].as_str().unwrap_or_default().to_owned();
        if self.components["messages"].get(&name).is_none() {
            self.problems.push(format!(
                "no message `{name}` in the specification: {message}"
            ));
            return;
        }
        let components = &self.components;
        let validator = self.validators.entry(name.clone()).or_insert_with(|| {
            let schema = json!({
                "$ref": format!("#/components/messages/{name}/payload"),
                "components": components,
            });
            jsonschema::options()
                .with_draft(jsonschema::Draft::Draft7)
                .build(&schema)
                .expect("the schema of the message is valid")
        });
        for error in validator.iter_errors(message) {
            let place = error.instance_path().to_string();
            let defect = |(message, at, _): &(&str, &str, &str)| *message == name && *at == place;
            if SPECIFICATION_DEFECTS.iter().any(defect) {
                continue;
            }
            self.problems
                .push(format!("{name} at `{place}`: {error}\n    in {message}"));
        }
        self.seen.insert(name);
    }
}

/// A simulated Remote whose every received message is checked.
struct Checked {
    remote: RemoteSimulator,
    contract: Contract,
}

impl Checked {
    async fn request(&mut self, msg: &str, data: Option<Value>) -> Value {
        let response = self.remote.request(msg, data).await.unwrap();
        self.contract.check(&response);
        response
    }

    async fn event(&mut self, msg: &str) -> Value {
        let event = self.remote.expect_event(msg).await.unwrap();
        self.contract.check(&event);
        event
    }

    async fn next(&mut self) -> Value {
        let message = self.remote.next_message().await.unwrap();
        self.contract.check(&message);
        message
    }

    /// Checks what the driver sent and no call has returned yet.
    async fn rest(&mut self) {
        let silence = Duration::from_millis(200);
        while let Ok(message) = tokio::time::timeout(silence, self.remote.next_message()).await {
            self.contract.check(&message.unwrap());
        }
    }
}

/// Executes every command.
#[derive(Clone)]
struct Accept;

impl<K: EntityKind> CommandHandler<K> for Accept {
    async fn command(&self, _: &EntityHandle<K>, _: K::Command) -> Result<(), CommandError> {
        Ok(())
    }
}

impl MediaBrowser for Accept {
    async fn browse(&self, request: BrowseRequest) -> Result<BrowseResult, CommandError> {
        if request.media_id.as_deref() == Some("missing") {
            return Err(CommandError::NotFound("no such media".into()));
        }
        let track = MediaItem::new("track-1", "So What")
            .subtitle("Kind of Blue")
            .artist("Miles Davis")
            .album("Kind of Blue")
            .media_class("track")
            .media_type("music")
            .thumbnail("http://hub.local/cover.png")
            .duration(562)
            .playable();
        let album = MediaItem::new("album-1", "Kind of Blue")
            .media_class("album")
            .browsable()
            .searchable()
            .items([track]);
        Ok(BrowseResult::new(album).total(1))
    }

    async fn search(&self, _: SearchRequest) -> Result<SearchResult, CommandError> {
        let found = MediaItem::new("track-1", "So What")
            .media_class("track")
            .playable();
        Ok(SearchResult::new([found]).total(1))
    }
}

/// A form with a field of every type.
fn form() -> Form {
    Form::new(Text::en("Device").with("de", "Gerät"))
        .field(Field::label("info", "Note", "Enter what the device shows."))
        .field(
            Field::text("address", "Address")
                .value("10.0.0.5")
                .pattern("^[0-9.]+$"),
        )
        .field(Field::password("password", "Password"))
        .field(Field::textarea("notes", "Notes"))
        .field(
            Field::number("port", "Port", 8080)
                .min(1)
                .max(65535)
                .steps(1)
                .decimals(0)
                .unit("TCP"),
        )
        .field(Field::checkbox("secure", "Secure", true))
        .field(
            Field::dropdown("model", "Model", [("a", "Model A"), ("b", "Model B")]).selected("b"),
        )
}

/// A setup with a page of each kind. The address `refused` fails it.
async fn setup(mut ctx: SetupContext) -> Result<(), SetupError> {
    if ctx.values().get("address") == Some("refused") {
        return Err(SetupError::connection_refused(
            "The device does not answer.",
        ));
    }
    ctx.ask(form()).await?;
    ctx.ask_again(form(), "The password is wrong.").await?;
    let confirmation = Confirmation::new("Pairing")
        .message("Press the button on the device.")
        .image("iVBORw0KGgo=")
        .footer("It blinks when it is ready.");
    ctx.confirm(confirmation).await
}

/// A voice command with every report.
async fn assistant(mut session: VoiceSession) -> Result<(), VoiceError> {
    session.ready().await?;
    let mut heard = 0;
    while let Some(chunk) = session.next_chunk().await? {
        heard += chunk.len();
    }
    if heard == 1 {
        return Err(VoiceError::service_unavailable("the assistant is offline"));
    }
    session.transcript("turn on the light").await?;
    session.text_response(true, "Done").await?;
    session
        .speech_response("http://hub.local/answer.mp3", "audio/mpeg")
        .await
}

/// A running driver with a setup flow and a token, and its metadata filled in.
async fn driver() -> (IntegrationHandle, std::net::SocketAddr, oneshot::Sender<()>) {
    let developer = Developer::named("Example Ltd")
        .with_url("https://example.com")
        .with_email("dev@example.com");
    let metadata = DriverMetadata::new(
        "contract-driver",
        Text::en("Contract driver").with("de", "Vertragstreiber"),
        "1.2.3",
    )
    .unwrap()
    .with_min_core_api("0.20.0")
    .with_icon("uc:integration")
    .with_description(Text::en("A driver that sends every message."))
    .with_developer(developer)
    .with_home_page("https://example.com/driver")
    .with_release_date("2026-12-11")
    .with_setup_form(form());
    let builder = Integration::builder(metadata)
        .listen(([127, 0, 0, 1], 0))
        .mdns(false)
        .auth_token(TOKEN)
        .setup(setup);
    // Artwork in all sizes, kept in memory.
    #[cfg(feature = "artwork")]
    let builder = builder.artwork(
        ucr_integration::artwork::ArtworkConfig::new()
            .all_sizes(true)
            .cache_size_mb(0),
    );
    let integration = builder.bind().await.unwrap();
    let (handle, addr) = (integration.handle(), integration.local_addr());
    let (stop, stopped) = oneshot::channel::<()>();
    tokio::spawn(integration.run_until(async {
        let _ = stopped.await;
    }));
    (handle, addr, stop)
}

/// Adds an entity of every kind, with attributes where the kind has some.
async fn add_entities(
    handle: &IntegrationHandle,
) -> (
    EntityHandle<Light>,
    EntityHandle<Webview>,
    EntityHandle<MediaPlayer>,
) {
    async fn add<K: EntityKind>(handle: &IntegrationHandle, entity: Entity<K>) -> EntityHandle<K> {
        handle.add_entity(entity, Accept).await.unwrap()
    }
    add(handle, Button::entity("button.bell", "Bell")).await;
    add(
        handle,
        Switch::entity("switch.desk", "Desk").with_attributes(SwitchState::On),
    )
    .await;
    let features = [ClimateFeature::OnOff, ClimateFeature::TargetTemperature];
    let climate = Climate::entity("climate.living", "Living room")
        .with_features(features)
        .with_temperature_range(10.0, 30.0)
        .with_target_temperature_step(0.5);
    add(handle, climate).await;
    add(handle, Cover::entity("cover.blinds", "Blinds")).await;
    add(handle, IrEmitter::entity("ir.dock", "Dock")).await;
    add(
        handle,
        Number::entity("number.level", "Level").with_range(Some(0.0), Some(10.0)),
    )
    .await;
    let light = Light::entity("light.desk", "Desk lamp")
        .with_features([LightFeature::OnOff, LightFeature::Dim, LightFeature::Color])
        .with_attributes(LightUpdate::new().state(LightState::On).brightness(120));
    let light = add(handle, light).await;
    let select = Select::entity("select.input", "Input").with_attributes(
        SelectUpdate::new()
            .state(SelectState::On)
            .options(["HDMI 1", "HDMI 2"])
            .current_option("HDMI 1"),
    );
    add(handle, select).await;
    let sensor = Sensor::entity("sensor.outside", "Outside")
        .with_device_class(SensorDeviceClass::Temperature)
        .with_attributes(
            SensorUpdate::new()
                .state(SensorState::On)
                .value(21.5)
                .unit("°C"),
        );
    handle.add_entity(sensor, NoCommands).await.unwrap();
    let page = Page::new("main", "Main").item(Item::text("Menu").command("MENU").size(2, 1));
    let remote = Remote::entity("remote.projector", "Projector")
        .with_simple_commands(["MENU"])
        .with_button_mapping([ButtonMapping::new(PhysicalButton::Menu).short_press("MENU")])
        .with_user_interface(UserInterface::new().page(page));
    add(handle, remote).await;
    let dashboard = Webview::entity("dashboard", "Dashboard", "https://hub.local/energy")
        .with_auth(WebviewAuth::bearer("a-token"))
        .with_certificate("ab".repeat(32))
        .with_cookie(
            WebviewCookie::new("layout", "compact")
                .path("/")
                .http_only(),
        )
        .with_zoom(70)
        .with_background_color("#102030")
        .with_navigation()
        .with_reload_interval(60)
        .with_device_api()
        .with_button(PhysicalButton::Back, WebviewFunction::BackOrClose.into());
    let dashboard = handle.add_entity(dashboard, NoCommands).await.unwrap();

    let player = MediaPlayer::entity("media_player.living", "Living room")
        .with_features([
            MediaPlayerFeature::OnOff,
            MediaPlayerFeature::Volume,
            MediaPlayerFeature::MediaTitle,
            MediaPlayerFeature::MediaPosition,
            MediaPlayerFeature::BrowseMedia,
            MediaPlayerFeature::SearchMedia,
        ])
        .with_attributes(
            MediaPlayerUpdate::new()
                .state(MediaPlayerState::Playing)
                .volume(30)
                .title("So What")
                .duration(562)
                .position(12)
                .position_updated_at("2026-12-11T10:00:00.000Z"),
        );
    let player = handle.add_media_player(player, Accept).await.unwrap();
    let voice = VoiceAssistant::entity("voice.assistant", "Assistant")
        .with_features([VoiceAssistantFeature::Transcription])
        .with_audio(AudioConfig::new(1, 16000, SampleFormat::I16))
        .with_attributes(VoiceAssistantState::On);
    handle.add_voice_assistant(voice, assistant).await.unwrap();
    (light, dashboard, player)
}

async fn answer(remote: &mut Checked, data: Value) {
    let response = remote.request("set_driver_user_data", Some(data)).await;
    assert_eq!(response["code"], 200, "{response}");
}

/// A voice command with `audio` as its audio, up to the last event of the driver.
async fn voice_command(remote: &mut Checked, session_id: u32, audio: &[u8], last: &str) {
    let command = json!({
        "entity_id": "voice.assistant", "cmd_id": "voice_start",
        "params": { "session_id": session_id, "speech_response": true }
    });
    let response = remote.request("entity_command", Some(command)).await;
    assert_eq!(response["code"], 200, "{response}");
    assert_eq!(
        remote.event("assistant_event").await["msg_data"]["type"],
        "ready"
    );
    remote
        .remote
        .voice_begin(session_id, 1, 16000, "I16")
        .await
        .unwrap();
    remote.remote.voice_data(session_id, audio).await.unwrap();
    remote.remote.voice_end(session_id).await.unwrap();
    loop {
        if remote.event("assistant_event").await["msg_data"]["type"] == last {
            break;
        }
    }
}

#[tokio::test]
async fn every_message_of_a_driver_matches_the_integration_api() {
    let Some(contract) = Contract::load() else {
        assert!(
            std::env::var_os("CI").is_none(),
            "{SCHEMA_VARIABLE} is not set in CI"
        );
        eprintln!("skipped: {SCHEMA_VARIABLE} does not name the schema of the Integration API");
        return;
    };
    let (handle, addr, _stop) = driver().await;
    let (light, dashboard, _player) = add_entities(&handle).await;

    // Authentication by message, and the requests of the driver.
    let simulator = RemoteSimulator::builder(addr)
        .manual_authentication()
        .manual_answers();
    let mut remote = Checked {
        remote: simulator.connect().await.unwrap(),
        contract,
    };
    assert_eq!(remote.next().await["msg"], "auth_required");
    let auth = json!({ "token": TOKEN });
    remote
        .remote
        .send_text(&json!({ "kind": "req", "id": 1, "msg": "auth", "msg_data": auth }).to_string())
        .await
        .unwrap();
    assert_eq!(remote.next().await["msg"], "authentication");
    for _ in 0..3 {
        let request = remote.next().await;
        assert_eq!(request["kind"], "req", "{request}");
    }

    // The driver, its state and its entities.
    remote.request("get_driver_version", None).await;
    remote.request("get_driver_metadata", None).await;
    // Answered with the event.
    let state = remote.remote.send_request("get_device_state", None);
    state.await.unwrap();
    remote.event("device_state").await;
    for state in [
        DeviceState::Connecting,
        DeviceState::Connected,
        DeviceState::Error,
    ] {
        handle.set_device_state(state).await.unwrap();
        remote.event("device_state").await;
    }
    let available = remote.request("get_available_entities", None).await;
    assert_eq!(
        available["msg_data"]["available_entities"]
            .as_array()
            .unwrap()
            .len(),
        13
    );
    remote.request("subscribe_events", None).await;
    let states = remote.request("get_entity_states", None).await;
    assert_eq!(states["msg_data"].as_array().unwrap().len(), 13);
    light
        .update(LightUpdate::new().hue(200).saturation(90))
        .await
        .unwrap();
    remote.event("entity_change").await;
    dashboard.update(WebviewState::Unavailable).await.unwrap();
    remote.event("entity_change").await;
    // Artwork of the library: URLs in all sizes.
    #[cfg(feature = "artwork")]
    {
        let mut png = Vec::new();
        image::DynamicImage::new_rgb8(4, 4)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let cover = handle.artwork().load(png).await.unwrap();
        let update = MediaPlayerUpdate::new().artwork(&cover);
        _player.update(update).await.unwrap();
        let change = remote.event("entity_change").await;
        let url = &change["msg_data"]["attributes"]["media_image_url_small"];
        assert!(
            url.as_str().unwrap().starts_with("http://127.0.0.1:"),
            "{url}"
        );
    }

    // Commands, with and without success.
    let command =
        json!({ "entity_id": "light.desk", "cmd_id": "on", "params": { "brightness": 80 } });
    assert_eq!(
        remote.request("entity_command", Some(command)).await["code"],
        200
    );
    for command in [
        json!({ "entity_id": "light.desk", "cmd_id": "explode" }),
        json!({ "entity_id": "light.desk", "cmd_id": "on", "params": { "brightness": "bright" } }),
        json!({ "entity_id": "nothing", "cmd_id": "on" }),
    ] {
        let response = remote.request("entity_command", Some(command)).await;
        assert_ne!(response["code"], 200, "{response}");
    }
    assert_ne!(remote.request("no_such_request", None).await["code"], 200);

    // Media.
    let browse = json!({ "entity_id": "media_player.living" });
    assert_eq!(
        remote.request("browse_media", Some(browse)).await["msg"],
        "media_browse"
    );
    let missing = json!({ "entity_id": "media_player.living", "media_id": "missing" });
    assert_eq!(
        remote.request("browse_media", Some(missing)).await["msg"],
        "result"
    );
    let search = json!({ "entity_id": "media_player.living", "query": "what" });
    assert_eq!(
        remote.request("search_media", Some(search)).await["msg"],
        "media_search"
    );

    // A voice command with every report, and one that fails.
    voice_command(&mut remote, 8, &[0, 0], "finished").await;
    voice_command(&mut remote, 9, &[0], "error").await;

    // A setup with every kind of page, and one that fails. Entity events need the entity
    // types of the Remote, which this simulator has not told: a second one has.
    let setup = json!({ "setup_data": { "address": "10.0.0.5" }, "reconfigure": false });
    assert_eq!(
        remote.request("setup_driver", Some(setup)).await["code"],
        200
    );
    assert_eq!(
        remote.event("driver_setup_change").await["msg_data"]["state"],
        "SETUP"
    );
    let page = remote.event("driver_setup_change").await;
    assert!(
        page["msg_data"]["require_user_action"]["input"].is_object(),
        "{page}"
    );
    answer(
        &mut remote,
        json!({ "input_values": { "address": "10.0.0.5" } }),
    )
    .await;
    remote.event("driver_setup_change").await;
    answer(
        &mut remote,
        json!({ "input_values": { "address": "10.0.0.5" } }),
    )
    .await;
    let page = remote.event("driver_setup_change").await;
    assert!(
        page["msg_data"]["require_user_action"]["confirmation"].is_object(),
        "{page}"
    );
    answer(&mut remote, json!({ "confirm": true })).await;
    assert_eq!(
        remote.event("driver_setup_change").await["msg_data"]["state"],
        "OK"
    );
    let setup = json!({ "setup_data": { "address": "refused" } });
    assert_eq!(
        remote.request("setup_driver", Some(setup)).await["code"],
        200
    );
    remote.event("driver_setup_change").await;
    assert_eq!(
        remote.event("driver_setup_change").await["msg_data"]["state"],
        "ERROR"
    );
    remote.rest().await;

    let mut current = Checked {
        remote: RemoteSimulator::builder(addr)
            .header_token(TOKEN)
            .connect()
            .await
            .unwrap(),
        contract: remote.contract,
    };
    for _ in 0..3 {
        current.request("get_driver_version", None).await;
    }
    let extra = handle
        .add_entity(Switch::entity("switch.extra", "Extra"), Accept)
        .await
        .unwrap();
    current.event("entity_available").await;
    extra.remove().await.unwrap();
    current.event("entity_removed").await;
    current.rest().await;

    let contract = current.contract;
    assert!(
        contract.problems.is_empty(),
        "{} messages do not match the Integration API:\n{}",
        contract.problems.len(),
        contract.problems.join("\n")
    );
    let sent: BTreeSet<String> = SENT.iter().map(|name| (*name).to_owned()).collect();
    assert_eq!(contract.seen, sent, "the message types that were checked");
}
