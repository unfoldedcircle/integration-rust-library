//! Capability `device-setup`.

mod common;

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::Driver;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::Notify;
use ucr_integration::config::{
    ConfigStore, DeviceChange, DeviceChanges, DeviceConfig, DeviceStore,
};
use ucr_integration::i18n::Catalog;
use ucr_integration::setup::{
    Candidate, DeviceSetup, DeviceSetupFlow, Field, Form, SetupContext, SetupError,
};
use ucr_integration_testing::RemoteSimulator;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Tv {
    id: String,
    name: String,
    address: String,
    #[serde(default)]
    volume_step: u8,
}

impl DeviceConfig for Tv {
    fn id(&self) -> &str {
        &self.id
    }
    fn name(&self) -> &str {
        &self.name
    }
}

fn tv(id: &str) -> Tv {
    Tv {
        id: id.into(),
        name: format!("TV {id}"),
        address: format!("10.0.0.{id}"),
        volume_step: 1,
    }
}

/// The TVs 1 and 2 are in the network, TV 3 answers at its address only. Pairing asks for
/// the PIN 1234; the PIN `as 1` pairs the device as TV 1. The address `slow` and the PIN
/// `slow` wait until the test releases them. A volume step of 7 changes the id of a device
/// to 7, one of 8 to 1.
#[derive(Clone, Default)]
struct TvSetup {
    /// What the driver's part was asked to do.
    calls: Arc<Mutex<Vec<String>>>,
    release: Arc<Notify>,
}

impl TvSetup {
    fn called(&self, call: impl Into<String>) {
        self.calls.lock().unwrap().push(call.into());
    }

    fn calls(&self) -> Vec<String> {
        std::mem::take(&mut self.calls.lock().unwrap())
    }
}

fn candidate(id: &str) -> Candidate<Tv> {
    let tv = tv(id);
    Candidate::new(id, format!("{} ({})", tv.name, tv.address), tv)
}

impl DeviceSetup for TvSetup {
    type Device = Tv;
    type Found = Tv;
    const RECONFIGURES: bool = true;

    async fn discover(
        &self,
        _ctx: &SetupContext,
        address: Option<&str>,
    ) -> Result<Vec<Candidate<Tv>>, SetupError> {
        self.called(format!("discover {}", address.unwrap_or("all")));
        Ok(match address {
            None => vec![candidate("1"), candidate("2")],
            Some("10.0.0.3") => vec![candidate("3")],
            Some("10.0.0.1") => vec![candidate("1")],
            Some("slow") => {
                self.release.notified().await;
                self.called("discover returned");
                vec![candidate("3")]
            }
            Some(_) => Vec::new(),
        })
    }

    async fn pair(&self, ctx: &mut SetupContext, found: Tv) -> Result<Tv, SetupError> {
        self.called(format!("pair {}", found.id));
        let form = Form::new("Pairing").field(Field::text("pin", "PIN"));
        let mut input = ctx.ask(form.clone()).await?;
        loop {
            match input.text("pin")? {
                "1234" => return Ok(found),
                "as 1" => return Ok(tv("1")),
                "slow" => {
                    self.release.notified().await;
                    self.called("pair returned");
                    return Ok(found);
                }
                _ => input = ctx.ask_again(form.clone(), "Wrong PIN").await?,
            }
        }
    }

    async fn reconfigure(&self, ctx: &mut SetupContext, mut tv: Tv) -> Result<Tv, SetupError> {
        self.called(format!("reconfigure {}", tv.id));
        let step = Field::number("volume_step", "Volume step", tv.volume_step);
        let input = ctx.ask(Form::new("Settings").field(step)).await?;
        tv.volume_step = input.parse("volume_step")?;
        match tv.volume_step {
            7 => tv.id = "7".into(),
            8 => tv.id = "1".into(),
            _ => {}
        }
        Ok(tv)
    }
}

/// A driver with the standard flow, its store in a directory of its own, and what follows
/// the store.
struct Setup {
    driver: Driver,
    tvs: TvSetup,
    devices: DeviceStore<Tv>,
    changes: DeviceChanges<Tv>,
    dir: PathBuf,
}

impl Drop for Setup {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

async fn setup_with(stored: &[Tv]) -> Setup {
    setup_with_flow(stored, |flow| flow).await
}

async fn setup_with_flow(
    stored: &[Tv],
    configure: impl FnOnce(DeviceSetupFlow<TvSetup>) -> DeviceSetupFlow<TvSetup>,
) -> Setup {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let name = format!(
        "ucr-integration-setup-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    );
    let dir = std::env::temp_dir().join(name);
    let devices = DeviceStore::with(ConfigStore::at(dir.join("devices.json")))
        .await
        .unwrap();
    for tv in stored {
        devices.add_or_update(tv.clone()).await.unwrap();
    }
    let mut changes = devices.changes();
    for tv in stored {
        assert_eq!(changes.next().await, Some(DeviceChange::Added(tv.clone())));
    }
    let tvs = TvSetup::default();
    // The driver words one text of the pages for its devices.
    let own = r#"{ "setup": { "devices": { "address": { "note": "Leave empty to search for TVs." } } } }"#;
    let own = Catalog::builder().language("en_US", own).build().unwrap();
    let flow = configure(DeviceSetupFlow::new(tvs.clone(), devices.clone()).with_texts(&own));
    let driver = Driver::start_with(|builder| builder.setup(flow)).await;
    Setup {
        driver,
        tvs,
        devices,
        changes,
        dir,
    }
}

impl Setup {
    async fn remote(&self) -> RemoteSimulator {
        RemoteSimulator::connect(self.driver.addr).await.unwrap()
    }

    async fn change(&mut self) -> DeviceChange<Tv> {
        let change = tokio::time::timeout(Duration::from_secs(2), self.changes.next()).await;
        change.expect("a change in time").unwrap()
    }

    async fn no_change(&mut self) {
        let change = tokio::time::timeout(Duration::from_millis(100), self.changes.next()).await;
        assert!(change.is_err(), "unexpected change: {change:?}");
    }
}

/// The data of the next `driver_setup_change` event.
async fn setup_event(remote: &mut RemoteSimulator) -> Value {
    let event = remote.expect_event("driver_setup_change").await.unwrap();
    event["msg_data"].clone()
}

async fn start(remote: &mut RemoteSimulator, reconfigure: bool) {
    let data = json!({ "reconfigure": reconfigure, "setup_data": {} });
    let response = remote.request("setup_driver", Some(data)).await.unwrap();
    assert_eq!(response["code"], 200);
    assert_eq!(setup_event(remote).await["state"], "SETUP");
}

/// The next page: its title, and per field id the ids of its dropdown items, or `null` for
/// a field that is no dropdown.
async fn page(remote: &mut RemoteSimulator) -> (String, Value) {
    let event = setup_event(remote).await;
    assert_eq!(event["state"], "WAIT_USER_ACTION", "{event}");
    let input = &event["require_user_action"]["input"];
    let fields = input["settings"].as_array().unwrap().iter().map(|field| {
        let items = field["field"]["dropdown"]["items"].as_array();
        let ids = items.map(|items| items.iter().map(|item| item["id"].clone()).collect());
        (
            field["id"].as_str().unwrap().to_owned(),
            ids.map_or(Value::Null, Value::Array),
        )
    });
    (
        input["title"]["en"].as_str().unwrap().to_owned(),
        fields.collect(),
    )
}

async fn answer(remote: &mut RemoteSimulator, values: Value) {
    let data = json!({ "input_values": values });
    let response = remote
        .request("set_driver_user_data", Some(data))
        .await
        .unwrap();
    assert_eq!(response["code"], 200, "{response}");
}

async fn result(remote: &mut RemoteSimulator) -> Value {
    let event = setup_event(remote).await;
    assert_eq!(event["event_type"], "STOP", "{event}");
    let error = event.get("error").cloned().unwrap_or(Value::Null);
    json!([event["state"], error])
}

const OK: &str = r#"["OK",null]"#;

#[tokio::test]
async fn a_first_setup_finds_pairs_and_stores_a_device() {
    // What is stored from an earlier installation is replaced once a device is paired.
    let mut setup = setup_with(&[tv("9")]).await;
    let mut remote = setup.remote().await;
    start(&mut remote, false).await;

    let (title, fields) = page(&mut remote).await;
    assert_eq!(title, "Setup mode");
    assert_eq!(fields, json!({ "info": null, "address": null }));
    answer(&mut remote, json!({ "address": "  " })).await;

    let (title, fields) = page(&mut remote).await;
    assert_eq!(title, "Select your device");
    assert_eq!(fields, json!({ "choice": ["1", "2"] }));
    answer(&mut remote, json!({ "choice": "2" })).await;

    // The questions of the driver.
    assert_eq!(page(&mut remote).await.0, "Pairing");
    answer(&mut remote, json!({ "pin": "0000" })).await;
    assert_eq!(page(&mut remote).await.0, "Pairing");
    setup.no_change().await;
    answer(&mut remote, json!({ "pin": "1234" })).await;

    assert_eq!(result(&mut remote).await.to_string(), OK);
    assert_eq!(setup.change().await, DeviceChange::Removed(tv("9")));
    assert_eq!(setup.change().await, DeviceChange::Added(tv("2")));
    assert_eq!(setup.tvs.calls(), ["discover all", "pair 2"]);
    assert_eq!(setup.devices.all(), [tv("2")]);
}

#[tokio::test]
async fn a_device_at_an_address_is_paired_without_a_choice() {
    let mut setup = setup_with(&[]).await;
    let mut remote = setup.remote().await;
    start(&mut remote, false).await;
    assert_eq!(page(&mut remote).await.0, "Setup mode");
    answer(&mut remote, json!({ "address": " 10.0.0.3 " })).await;
    assert_eq!(page(&mut remote).await.0, "Pairing");
    answer(&mut remote, json!({ "pin": "1234" })).await;
    assert_eq!(result(&mut remote).await.to_string(), OK);
    assert_eq!(setup.change().await, DeviceChange::Added(tv("3")));
    assert_eq!(setup.tvs.calls(), ["discover 10.0.0.3", "pair 3"]);

    // Nothing at the address: the device of before stays.
    start(&mut remote, false).await;
    assert_eq!(page(&mut remote).await.0, "Setup mode");
    answer(&mut remote, json!({ "address": "10.0.0.77" })).await;
    assert_eq!(result(&mut remote).await[1], "NOT_FOUND");
    setup.no_change().await;
    assert_eq!(setup.devices.all(), [tv("3")]);
}

#[tokio::test]
async fn a_reconfiguration_adds_a_device_that_is_not_configured() {
    let mut setup = setup_with(&[tv("1")]).await;
    let mut remote = setup.remote().await;
    start(&mut remote, true).await;

    let (title, fields) = page(&mut remote).await;
    assert_eq!(title, "Configuration mode");
    assert_eq!(
        fields,
        json!({
            "choice": ["1"],
            "action": ["configure", "add", "remove", "reset", "backup_restore"]
        })
    );
    answer(&mut remote, json!({ "choice": "1", "action": "add" })).await;
    assert_eq!(page(&mut remote).await.0, "Setup mode");
    answer(&mut remote, json!({ "address": "" })).await;
    // The configured TV 1 is not offered again.
    assert_eq!(page(&mut remote).await.1, json!({ "choice": ["2"] }));
    answer(&mut remote, json!({ "choice": "2" })).await;
    assert_eq!(page(&mut remote).await.0, "Pairing");
    answer(&mut remote, json!({ "pin": "1234" })).await;
    assert_eq!(result(&mut remote).await.to_string(), OK);
    assert_eq!(setup.change().await, DeviceChange::Added(tv("2")));
    assert_eq!(setup.devices.all(), [tv("1"), tv("2")]);

    // The address of a configured device, and a search that finds only configured ones.
    for address in ["10.0.0.1", ""] {
        start(&mut remote, true).await;
        assert_eq!(page(&mut remote).await.0, "Configuration mode");
        answer(&mut remote, json!({ "choice": "1", "action": "add" })).await;
        assert_eq!(page(&mut remote).await.0, "Setup mode");
        answer(&mut remote, json!({ "address": address })).await;
        assert_eq!(
            result(&mut remote).await[1],
            "ALREADY_CONFIGURED",
            "{address}"
        );
    }

    // The driver pairs the chosen device as one that is configured.
    start(&mut remote, true).await;
    assert_eq!(page(&mut remote).await.0, "Configuration mode");
    answer(&mut remote, json!({ "choice": "1", "action": "add" })).await;
    assert_eq!(page(&mut remote).await.0, "Setup mode");
    answer(&mut remote, json!({ "address": "10.0.0.3" })).await;
    assert_eq!(page(&mut remote).await.0, "Pairing");
    answer(&mut remote, json!({ "pin": "as 1" })).await;
    assert_eq!(result(&mut remote).await[1], "ALREADY_CONFIGURED");
    setup.no_change().await;
    assert_eq!(setup.devices.all(), [tv("1"), tv("2")]);
}

#[tokio::test]
async fn a_reconfiguration_changes_removes_and_resets() {
    let mut setup = setup_with(&[tv("1"), tv("2")]).await;
    let mut remote = setup.remote().await;

    // Configure: the questions of the driver, then the device with its new values.
    start(&mut remote, true).await;
    assert_eq!(page(&mut remote).await.0, "Configuration mode");
    answer(&mut remote, json!({ "choice": "2", "action": "configure" })).await;
    assert_eq!(page(&mut remote).await.0, "Settings");
    answer(&mut remote, json!({ "volume_step": "5" })).await;
    assert_eq!(result(&mut remote).await.to_string(), OK);
    let louder = Tv {
        volume_step: 5,
        ..tv("2")
    };
    assert_eq!(
        setup.change().await,
        DeviceChange::Updated {
            old: tv("2"),
            new: louder.clone()
        }
    );
    assert_eq!(setup.tvs.calls(), ["reconfigure 2"]);

    // Remove.
    start(&mut remote, true).await;
    assert_eq!(page(&mut remote).await.0, "Configuration mode");
    answer(&mut remote, json!({ "choice": "1", "action": "remove" })).await;
    assert_eq!(result(&mut remote).await.to_string(), OK);
    assert_eq!(setup.change().await, DeviceChange::Removed(tv("1")));

    // A choice that is not in the list.
    start(&mut remote, true).await;
    assert_eq!(page(&mut remote).await.0, "Configuration mode");
    answer(&mut remote, json!({ "choice": "1", "action": "remove" })).await;
    assert_eq!(result(&mut remote).await[0], "ERROR");
    setup.no_change().await;

    // Reset: a first setup, whose device replaces the list.
    start(&mut remote, true).await;
    assert_eq!(page(&mut remote).await.0, "Configuration mode");
    answer(&mut remote, json!({ "choice": "2", "action": "reset" })).await;
    assert_eq!(page(&mut remote).await.0, "Setup mode");
    setup.no_change().await;
    answer(&mut remote, json!({ "address": "" })).await;
    assert_eq!(page(&mut remote).await.1, json!({ "choice": ["1", "2"] }));
    answer(&mut remote, json!({ "choice": "1" })).await;
    assert_eq!(page(&mut remote).await.0, "Pairing");
    answer(&mut remote, json!({ "pin": "1234" })).await;
    assert_eq!(result(&mut remote).await.to_string(), OK);
    assert_eq!(setup.change().await, DeviceChange::Removed(louder));
    assert_eq!(setup.change().await, DeviceChange::Added(tv("1")));

    // With no device, the menu offers to add one.
    setup.devices.clear().await.unwrap();
    start(&mut remote, true).await;
    assert_eq!(
        page(&mut remote).await.1,
        json!({ "choice": [""], "action": ["add", "backup_restore"] })
    );
}

#[tokio::test]
async fn a_device_changed_to_another_id_takes_the_place_of_the_chosen_one() {
    let mut setup = setup_with(&[tv("1"), tv("2"), tv("3")]).await;
    let mut remote = setup.remote().await;
    let configure = async |remote: &mut RemoteSimulator, step: &str| {
        start(remote, true).await;
        assert_eq!(page(remote).await.0, "Configuration mode");
        answer(remote, json!({ "choice": "2", "action": "configure" })).await;
        assert_eq!(page(remote).await.0, "Settings");
        answer(remote, json!({ "volume_step": step })).await;
        result(remote).await
    };

    // The id of another configured device is refused.
    assert_eq!(configure(&mut remote, "8").await[1], "ALREADY_CONFIGURED");
    setup.no_change().await;

    // A new id: in the place of TV 2, in one write.
    assert_eq!(configure(&mut remote, "7").await.to_string(), OK);
    let seven = Tv {
        id: "7".into(),
        volume_step: 7,
        ..tv("2")
    };
    assert_eq!(setup.change().await, DeviceChange::Removed(tv("2")));
    assert_eq!(setup.change().await, DeviceChange::Added(seven.clone()));
    assert_eq!(setup.devices.all(), [tv("1"), seven, tv("3")]);
}

/// The page of the backup: the text of its field `config`, and the English error it shows.
async fn backup_page(remote: &mut RemoteSimulator) -> (String, Value) {
    let event = setup_event(remote).await;
    assert_eq!(event["state"], "WAIT_USER_ACTION", "{event}");
    let input = &event["require_user_action"]["input"];
    assert_eq!(input["title"]["en"], "Backup and restore");
    let settings = input["settings"].as_array().unwrap();
    let ids: Vec<&Value> = settings.iter().map(|field| &field["id"]).collect();
    assert_eq!(ids, [&json!("info"), &json!("config")]);
    let text = settings[1]["field"]["textarea"]["value"].as_str().unwrap();
    (text.to_owned(), event["error_message"]["en"].clone())
}

async fn open_backup(remote: &mut RemoteSimulator) -> String {
    start(remote, true).await;
    assert_eq!(page(remote).await.0, "Configuration mode");
    answer(remote, json!({ "choice": "", "action": "backup_restore" })).await;
    let (text, error) = backup_page(remote).await;
    assert_eq!(error, Value::Null);
    text
}

#[tokio::test]
async fn the_devices_are_backed_up_and_restored() {
    let mut setup = setup_with(&[tv("1"), tv("2")]).await;
    let mut remote = setup.remote().await;

    // The backup: the devices as the store keeps them. Sent back as it is, or with other
    // white space, it changes nothing.
    let text = open_backup(&mut remote).await;
    let backup: Vec<Tv> = serde_json::from_str(&text).unwrap();
    assert_eq!(backup, [tv("1"), tv("2")]);
    answer(&mut remote, json!({ "config": text })).await;
    assert_eq!(result(&mut remote).await.to_string(), OK);
    open_backup(&mut remote).await;
    answer(
        &mut remote,
        json!({ "config": serde_json::to_string(&backup).unwrap() }),
    )
    .await;
    assert_eq!(result(&mut remote).await.to_string(), OK);
    setup.no_change().await;

    // A restore replaces all devices. A backup of an older version, without `volume_step`,
    // is read as the store reads its file.
    open_backup(&mut remote).await;
    let restored = r#"[{ "id": "3", "name": "TV 3", "address": "10.0.0.3" }, "#.to_owned()
        + &serde_json::to_string(&tv("2")).unwrap()
        + "]";
    answer(&mut remote, json!({ "config": restored })).await;
    assert_eq!(result(&mut remote).await.to_string(), OK);
    let three = Tv {
        volume_step: 0,
        ..tv("3")
    };
    assert_eq!(setup.change().await, DeviceChange::Removed(tv("1")));
    assert_eq!(setup.change().await, DeviceChange::Added(three.clone()));
    setup.no_change().await;
    assert_eq!(setup.devices.all(), [three, tv("2")]);
}

#[tokio::test]
async fn a_text_that_is_not_a_backup_changes_nothing() {
    let mut setup = setup_with(&[tv("1")]).await;
    let mut remote = setup.remote().await;
    open_backup(&mut remote).await;

    // Not JSON: the page again, with the text and where it could not be read.
    let broken = "[{ \"id\": \"1\",\n  \"name\": secret }]";
    answer(&mut remote, json!({ "config": broken })).await;
    let (text, error) = backup_page(&mut remote).await;
    assert_eq!(text, broken);
    assert_eq!(
        error,
        "This is not a backup of the devices of this driver (line 2, column 11)."
    );

    // JSON, but not a list of TVs; then an id twice.
    answer(&mut remote, json!({ "config": r#"{ "devices": [] }"# })).await;
    assert!(
        backup_page(&mut remote)
            .await
            .1
            .as_str()
            .unwrap()
            .starts_with("This is not")
    );
    let twice = serde_json::to_string(&[tv("2"), tv("2")]).unwrap();
    answer(&mut remote, json!({ "config": twice })).await;
    let (text, error) = backup_page(&mut remote).await;
    assert_eq!(text, twice);
    assert_eq!(error, "A device is in the backup more than once.");
    let no_id = serde_json::to_string(&[tv("2"), tv("")]).unwrap();
    answer(&mut remote, json!({ "config": no_id })).await;
    assert_eq!(
        backup_page(&mut remote).await.1,
        "A device in the backup has no id."
    );
    setup.no_change().await;

    // An empty list is a backup: it removes all devices.
    answer(&mut remote, json!({ "config": "[]" })).await;
    assert_eq!(result(&mut remote).await.to_string(), OK);
    assert_eq!(setup.change().await, DeviceChange::Removed(tv("1")));
}

#[cfg(feature = "logging")]
#[tokio::test]
async fn the_expert_settings_override_the_log_level_and_set_it_back() {
    use ucr_integration::logging::{self, Level};

    // The override is kept in the configuration directory; what is there before stays.
    let file = ucr_integration::config::config_dir().join("log_level.json");
    let before = std::fs::read(&file).ok();
    let _ = std::fs::remove_file(&file);
    let log = logging::init_with_level(Level::Info);
    let setup = setup_with_flow(&[tv("1")], |flow| flow.with_log_level(log.clone())).await;
    let mut remote = setup.remote().await;

    // The expert page: the default is selected.
    let mut expert = async |level: &str| {
        start(&mut remote, true).await;
        let (_, fields) = page(&mut remote).await;
        assert_eq!(fields["expert"], Value::Null);
        // Ticked, the expert settings come instead of the action.
        let menu = json!({ "choice": "1", "action": "remove", "expert": "true" });
        answer(&mut remote, menu).await;
        let event = setup_event(&mut remote).await;
        let field = event["require_user_action"]["input"]["settings"][1].clone();
        answer(&mut remote, json!({ "log_level": level })).await;
        assert_eq!(result(&mut remote).await.to_string(), OK);
        field
    };
    let field = expert("debug").await;
    assert_eq!(field["id"], "log_level");
    let dropdown = &field["field"]["dropdown"];
    assert_eq!(dropdown["value"], "default");
    assert_eq!(dropdown["items"][0]["label"]["en"], "Default (info)");
    assert_eq!(log.level(), Level::Debug);
    let kept = std::fs::read_to_string(&file);

    // Back to the default.
    let field = expert("default").await;
    assert_eq!(field["field"]["dropdown"]["value"], "debug");
    assert_eq!(log.level(), Level::Info);
    let gone = !file.exists();
    if let Some(before) = before {
        std::fs::write(&file, before).unwrap();
    }
    assert_eq!(kept.unwrap(), "\"debug\"");
    assert!(gone);
    assert_eq!(setup.devices.all(), [tv("1")]);
}

#[tokio::test]
async fn an_aborted_setup_ends_the_search_and_the_pairing_and_stores_nothing() {
    let mut setup = setup_with(&[tv("9")]).await;
    let mut remote = setup.remote().await;
    let abort = async |remote: &mut RemoteSimulator| {
        let none = Some(json!({ "error": "NONE" }));
        remote.send_event("abort_driver_setup", none).await.unwrap();
        // Until the driver has seen it.
        remote.request("get_driver_version", None).await.unwrap();
    };

    // During the search.
    start(&mut remote, false).await;
    assert_eq!(page(&mut remote).await.0, "Setup mode");
    answer(&mut remote, json!({ "address": "slow" })).await;
    abort(&mut remote).await;
    // During the pairing.
    start(&mut remote, false).await;
    assert_eq!(page(&mut remote).await.0, "Setup mode");
    answer(&mut remote, json!({ "address": "10.0.0.3" })).await;
    assert_eq!(page(&mut remote).await.0, "Pairing");
    answer(&mut remote, json!({ "pin": "slow" })).await;
    abort(&mut remote).await;
    // During the pairing of a reset.
    start(&mut remote, true).await;
    assert_eq!(page(&mut remote).await.0, "Configuration mode");
    answer(&mut remote, json!({ "choice": "9", "action": "reset" })).await;
    assert_eq!(page(&mut remote).await.0, "Setup mode");
    answer(&mut remote, json!({ "address": "10.0.0.3" })).await;
    assert_eq!(page(&mut remote).await.0, "Pairing");
    answer(&mut remote, json!({ "pin": "slow" })).await;
    abort(&mut remote).await;

    // None went on: what waited was dropped.
    tokio::time::sleep(Duration::from_millis(100)).await;
    setup.tvs.release.notify_waiters();
    setup.no_change().await;
    assert_eq!(
        setup.tvs.calls(),
        [
            "discover slow",
            "discover 10.0.0.3",
            "pair 3",
            "discover 10.0.0.3",
            "pair 3"
        ]
    );
    // A first setup or a reset that is aborted keeps the devices of before.
    assert_eq!(setup.devices.all(), [tv("9")]);
}

#[tokio::test]
async fn the_pages_come_in_the_languages_of_the_catalog() {
    let setup = setup_with(&[tv("1")]).await;
    let mut remote = setup.remote().await;

    start(&mut remote, true).await;
    let menu = setup_event(&mut remote).await;
    let menu = &menu["require_user_action"]["input"];
    // An entry for each of the 15 languages of the library, and the English one.
    let title = menu["title"].as_object().unwrap();
    assert_eq!(title.len(), 16, "{title:?}");
    for (language, text) in [
        ("en", "Configuration mode"),
        ("en_US", "Configuration mode"),
        ("de_DE", "Konfigurationsmodus"),
        ("fr_FR", "Mode de configuration"),
        ("pl_PL", "Tryb konfiguracji"),
    ] {
        assert_eq!(title[language], text);
    }
    let actions = &menu["settings"][1];
    assert_eq!(actions["label"]["de_DE"], "Aktion");
    let configure = &actions["field"]["dropdown"]["items"][0]["label"];
    assert_eq!(configure["fr_FR"], "Configurer l'appareil sélectionné");
    answer(&mut remote, json!({ "choice": "1", "action": "add" })).await;

    // The text of the driver in its language, the text of the library in the others.
    let address = setup_event(&mut remote).await;
    let note = &address["require_user_action"]["input"]["settings"][0]["field"]["label"]["value"];
    assert_eq!(note["en"], "Leave empty to search for TVs.");
    assert_eq!(note["en_US"], "Leave empty to search for TVs.");
    assert_eq!(
        note["de_DE"],
        "Adresse leer lassen, um Geräte im Netzwerk zu suchen."
    );

    // An error of the flow.
    answer(&mut remote, json!({ "address": "10.0.0.77" })).await;
    let stop = setup_event(&mut remote).await;
    assert_eq!(stop["error"], "NOT_FOUND");
    assert_eq!(
        stop["error_message"]["de_DE"],
        "Es wurde kein Gerät gefunden."
    );
}
