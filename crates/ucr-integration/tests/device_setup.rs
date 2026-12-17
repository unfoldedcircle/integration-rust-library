//! Capability `device-setup`.

mod common;

use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::Driver;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::Notify;
use tracing_subscriber::fmt::MakeWriter;
use ucr_integration::Text;
use ucr_integration::config::{
    ConfigStore, DeviceChange, DeviceChanges, DeviceConfig, DeviceStore,
};
use ucr_integration::i18n::Catalog;
use ucr_integration::setup::{
    Candidate, Confirmation, DeviceSetup, DeviceSetupFlow, Field, Form, InputValues, MenuAction,
    Search, SearchContext, SettingsContext, SetupError, SetupUi,
};
use ucr_integration_testing::RemoteSimulator;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Tv {
    id: String,
    name: String,
    address: String,
    #[serde(default)]
    volume_step: u8,
    #[serde(default)]
    port: u16,
    #[serde(default)]
    zones: u8,
    /// Other ids of the TV, such as one of an older firmware.
    #[serde(default)]
    aliases: Vec<String>,
}

impl DeviceConfig for Tv {
    fn id(&self) -> &str {
        &self.id
    }
    fn name(&self) -> &str {
        &self.name
    }
    fn matches(&self, id: &str) -> bool {
        self.id == id || self.aliases.iter().any(|alias| alias == id)
    }
}

fn tv(id: &str) -> Tv {
    Tv {
        id: id.into(),
        name: format!("TV {id}"),
        address: format!("10.0.0.{id}"),
        volume_step: 1,
        port: 8080,
        zones: 0,
        aliases: Vec::new(),
    }
}

/// The TVs 1 and 2 are in the network, TV 3 and TV 4, which has zones, answer at their
/// address only; the address `speakers` has TV 1, 2 and 5, the address `twice` has TV 1 twice
/// and TV 2, the address `updated` has TV 11. The address `tv.local` is rejected, any other
/// finds nothing. A value `first` of the search, as of the intro page, is noted. With
/// `search_page`, a pre-search page "Region" asks for `first`; the region `none` finds nothing.
///
/// Pairing asks for the PIN 1234; the PIN `as 1` pairs the device as TV 1, `fail` fails. The
/// address `slow` and the PIN `slow` wait until the test releases them.
///
/// The settings pages are `connection`, with the volume step and the port, for a TV with a
/// port, `zones`, for a TV with zones, and with `expert_pages` `advanced`, only in the advanced
/// setup. `expert_only` shows `connection` also only in the advanced setup. With `expert_pages`
/// in the advanced setup, the search and the pairing are noted. A volume step of 7 changes the id of a device to 7, one of 8 to 1, and one
/// of 9 waits until the test releases it.
///
/// The settings pages don't change the address: the one stored meanwhile is kept.
///
/// The own actions, of those the test offers: `repair` pairs the chosen TV again, `info`
/// changes nothing, `new` returns TV 6, `steal` returns the selected TV as TV 1, `again` asks
/// again without having asked, and `slow` waits until the test releases it.
#[derive(Clone)]
struct TvSetup {
    /// What the driver's part was asked to do.
    calls: Arc<Mutex<Vec<String>>>,
    release: Arc<Notify>,
    /// Whether the driver has settings pages.
    settings: bool,
    /// Whether the network has no TVs.
    empty_network: bool,
    /// Whether the page `connection` is shown in the advanced setup only.
    expert_only: bool,
    /// Whether the advanced setup has the page `advanced` and is noted.
    expert_pages: bool,
    /// Whether the driver has a pre-search page.
    search_page: bool,
    /// Whether the pre-search page has a field `address` of its own.
    own_address: bool,
    /// The own actions of the menu.
    actions: Vec<MenuAction>,
    /// The ids of the TVs that need to be paired again.
    unpaired: Vec<String>,
}

impl Default for TvSetup {
    fn default() -> Self {
        Self {
            calls: Arc::default(),
            release: Arc::default(),
            settings: true,
            empty_network: false,
            expert_only: false,
            expert_pages: false,
            search_page: false,
            own_address: false,
            actions: vec![
                MenuAction::for_device("repair", "Pair again"),
                MenuAction::new("info", "Information"),
            ],
            unpaired: Vec::new(),
        }
    }
}

impl TvSetup {
    fn with_actions(actions: Vec<MenuAction>) -> Self {
        Self {
            actions,
            ..Self::default()
        }
    }
}

impl TvSetup {
    fn called(&self, call: impl Into<String>) {
        self.calls.lock().unwrap().push(call.into());
    }

    fn calls(&self) -> Vec<String> {
        std::mem::take(&mut self.calls.lock().unwrap())
    }
}

fn candidate(tv: Tv) -> Candidate<Tv> {
    Candidate::new(tv.id.clone(), format!("{} ({})", tv.name, tv.address), tv)
}

impl DeviceSetup for TvSetup {
    type Device = Tv;
    type Found = Tv;
    const SETTINGS_PAGES: &'static [&'static str] = &["connection", "zones", "advanced"];

    fn search_form(&self, ctx: &SearchContext) -> Option<Form> {
        let title = match ctx.adding() {
            true => "Region of the new TV",
            false => "Region",
        };
        let region = Field::text("first", "Region");
        let mut form = Form::new(title).field(region);
        if self.own_address {
            // On the address page, the library's address is enough.
            if !ctx.address_page() {
                form = form.field(Field::text("address", "Address on the hub"));
            }
            // An id of the library is left out.
            form = form.field(Field::text("uc.address", "Not the library's"));
        }
        self.search_page.then_some(form)
    }

    async fn discover(&self, search: &Search) -> Result<Vec<Candidate<Tv>>, SetupError> {
        let address = search.address();
        self.called(format!("discover {}", address.unwrap_or("all")));
        if let Some(first) = search.values().get("first") {
            self.called(format!("search first {first}"));
        }
        if search.expert() && self.expert_pages {
            self.called("search expert");
        }
        let found = match address {
            None if self.empty_network || search.values().get("first") == Some("none") => {
                Vec::new()
            }
            None => vec![tv("1"), tv("2")],
            Some("10.0.0.3") => vec![tv("3")],
            Some("10.0.0.4") => vec![Tv {
                zones: 2,
                ..tv("4")
            }],
            Some("10.0.0.1") => vec![tv("1")],
            // TV 1 after an update of its firmware.
            Some("updated") => vec![tv("11")],
            Some("speakers") => vec![tv("1"), tv("2"), tv("5")],
            Some("twice") => {
                let other = Tv {
                    name: "TV 1 again".into(),
                    ..tv("1")
                };
                vec![tv("1"), other, tv("2")]
            }
            Some("tv.local") => return Err(SetupError::invalid_input("Not an IP address")),
            Some("slow") => {
                self.release.notified().await;
                self.called("discover returned");
                vec![tv("3")]
            }
            Some(_) => Vec::new(),
        };
        Ok(found.into_iter().map(candidate).collect())
    }

    async fn pair(&self, ui: &mut SetupUi, found: Tv) -> Result<Tv, SetupError> {
        let volume = if ui.answers().checked("volume") {
            " volume"
        } else {
            ""
        };
        self.called(format!("pair {}{volume}", found.id));
        if let Some(first) = ui.answers().get("first") {
            self.called(format!("pair first {first}"));
        }
        if ui.expert() && self.expert_pages {
            self.called("pair expert");
        }
        let form = Form::new("Pairing").field(Field::text("pin", "PIN"));
        let mut input = ui.ask(form).await?;
        loop {
            match input.text("pin")? {
                "1234" => return Ok(found),
                "as 1" => return Ok(tv("1")),
                "fail" => return Err(SetupError::authorization("Not paired")),
                "slow" => {
                    self.release.notified().await;
                    self.called("pair returned");
                    return Ok(found);
                }
                _ => input = ui.ask_again("Wrong PIN").await?,
            }
        }
    }

    fn settings_form(&self, page: &str, tv: &Tv, ctx: &SettingsContext) -> Option<Form> {
        if !self.settings {
            return None;
        }
        match page {
            "connection" if tv.port > 0 && (ctx.expert() || !self.expert_only) => {
                let step = Field::number("volume_step", "Volume step", tv.volume_step);
                let port = Field::number("port", "Port", tv.port);
                Some(Form::new("Connection").field(step).field(port))
            }
            "zones" if tv.zones > 0 => {
                let zones = Field::number("zones", "Zones", tv.zones);
                Some(Form::new("Zones").field(zones))
            }
            "advanced" if ctx.expert() && self.expert_pages => {
                let wake = Field::checkbox("wake", "Wake on LAN", false);
                Some(Form::new("Advanced").field(wake))
            }
            _ => None,
        }
    }

    async fn apply_settings(
        &self,
        page: &str,
        mut tv: Tv,
        input: &InputValues,
    ) -> Result<Tv, SetupError> {
        self.called(format!("apply {page} {}", tv.id));
        if page == "advanced" {
            return Ok(tv);
        }
        if page == "zones" {
            tv.zones = input.parse("zones")?;
            return Ok(tv);
        }
        let port: u32 = input.parse("port")?;
        tv.port = u16::try_from(port).map_err(|_| SetupError::invalid_input("Not a port"))?;
        tv.volume_step = input.parse("volume_step")?;
        match tv.volume_step {
            6 => tv.address = "10.0.0.66".into(),
            7 => tv.id = "7".into(),
            8 => tv.id = "1".into(),
            9 => {
                self.release.notified().await;
                self.called("apply returned");
            }
            _ => {}
        }
        Ok(tv)
    }

    fn menu_actions(&self) -> Vec<MenuAction> {
        self.actions.clone()
    }

    async fn action(
        &self,
        ui: &mut SetupUi,
        action: &str,
        tv: Option<Tv>,
    ) -> Result<Option<Tv>, SetupError> {
        self.called(format!(
            "{action} {}",
            tv.as_ref().map_or("none", |tv| &tv.id)
        ));
        match (action, tv) {
            ("repair", Some(tv)) => {
                let tv = self.pair(ui, tv).await?;
                let name = format!("{} (paired again)", tv.name);
                Ok(Some(Tv { name, ..tv }))
            }
            ("info", None) => {
                ui.confirm(Confirmation::new("Information")).await?;
                Ok(None)
            }
            ("new", None) => Ok(Some(self::tv("6"))),
            ("move", None) => Ok(Some(Tv {
                address: "10.0.0.77".into(),
                ..self::tv("1")
            })),
            ("steal", Some(tv)) => Ok(Some(Tv {
                id: "1".into(),
                ..tv
            })),
            ("again", _) => {
                ui.ask_again("Again").await?;
                Ok(None)
            }
            ("slow", Some(tv)) => {
                self.release.notified().await;
                self.called("slow returned");
                Ok(Some(Tv {
                    name: "TV slow".into(),
                    ..tv
                }))
            }
            _ => Err(SetupError::not_supported()),
        }
    }

    async fn check_restore(&self, devices: &[Tv]) -> Result<(), SetupError> {
        // Port 1 stands for what only the driver can tell, such as a key that does not load.
        match devices.iter().find(|tv| tv.port == 1) {
            Some(tv) => Err(SetupError::invalid_input(format!(
                "{}: the port is not valid.",
                tv.name
            ))),
            None => Ok(()),
        }
    }

    fn attention(&self, tv: &Tv) -> Option<Text> {
        self.unpaired
            .contains(&tv.id)
            .then(|| Text::en("Pair again").with("de", "Erneut koppeln"))
    }

    fn merge(&self, before: Option<&Tv>, stored: &Tv, edited: Tv) -> Tv {
        let before = before.map(|tv| tv.address.as_str());
        self.called(format!("merge {}", before.unwrap_or("none")));
        // The address the driver learned, unless the setup changed it as well.
        match before.is_some_and(|address| address != edited.address) {
            true => edited,
            false => Tv {
                address: stored.address.clone(),
                ..edited
            },
        }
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
    setup_with_flow(stored, TvSetup::default(), |flow| flow).await
}

async fn setup_with_flow(
    stored: &[Tv],
    tvs: TvSetup,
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
    // The driver words one text of the pages for its devices.
    let own = r#"{ "setup": { "devices": { "address": { "note": "Enter the IP address of the TV." } } } }"#;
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

/// Starts a normal setup: the box of the advanced setup on the intro page is not ticked.
async fn start(remote: &mut RemoteSimulator, reconfigure: bool) {
    start_with(remote, reconfigure, json!({ "uc.expert": "false" })).await;
}

/// Starts an advanced setup: the box on the intro page is ticked.
async fn start_advanced(remote: &mut RemoteSimulator, reconfigure: bool) {
    start_with(remote, reconfigure, json!({ "uc.expert": "true" })).await;
}

/// Chooses to enter the address on the advanced page, and enters it.
async fn enter_address(remote: &mut RemoteSimulator, address: &str) {
    assert_eq!(page(remote).await.0, "Advanced setup");
    answer(remote, json!({ "uc.mode": "address" })).await;
    assert_eq!(page(remote).await.0, "Address of the device");
    answer(remote, json!({ "uc.address": address })).await;
}

/// Starts an advanced first setup with the device at the address.
async fn start_at(remote: &mut RemoteSimulator, address: &str) {
    start_advanced(remote, false).await;
    enter_address(remote, address).await;
}

/// Starts an advanced later setup whose menu action, `add` or `reset`, sets up the device at
/// the address.
async fn menu_at(remote: &mut RemoteSimulator, action: &str, address: &str) {
    start_advanced(remote, true).await;
    assert_eq!(page(remote).await.0, "Configuration mode");
    answer(remote, json!({ "uc.action": action })).await;
    enter_address(remote, address).await;
}

/// Starts a setup with the values of the intro page.
async fn start_with(remote: &mut RemoteSimulator, reconfigure: bool, first_page: Value) {
    let data = json!({ "reconfigure": reconfigure, "setup_data": first_page });
    let response = remote.request("setup_driver", Some(data)).await.unwrap();
    assert_eq!(response["code"], 200);
    assert_eq!(setup_event(remote).await["state"], "SETUP");
}

/// The title of a page, and per field id the ids of its dropdown items, or `null` for a field
/// that is no dropdown.
fn fields(event: &Value) -> (String, Value) {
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

/// The next page, which has no error: its title and fields, see [`fields`].
async fn page(remote: &mut RemoteSimulator) -> (String, Value) {
    let event = setup_event(remote).await;
    assert_eq!(event["error"], Value::Null, "{event}");
    fields(&event)
}

/// The next page, shown again with an error: its title and the English message.
async fn rejected_page(remote: &mut RemoteSimulator) -> (String, Value) {
    let event = setup_event(remote).await;
    assert_eq!(event["error"], "INVALID_INPUT", "{event}");
    (fields(&event).0, event["error_message"]["en"].clone())
}

async fn answer(remote: &mut RemoteSimulator, values: Value) {
    let data = json!({ "input_values": values });
    let response = remote
        .request("set_driver_user_data", Some(data))
        .await
        .unwrap();
    assert_eq!(response["code"], 200, "{response}");
}

async fn confirm(remote: &mut RemoteSimulator) {
    let data = json!({ "confirm": true });
    let response = remote
        .request("set_driver_user_data", Some(data))
        .await
        .unwrap();
    assert_eq!(response["code"], 200, "{response}");
}

/// Chooses the device on the device page, after checking its title and devices.
async fn device(remote: &mut RemoteSimulator, title: &str, devices: Value, chosen: &str) {
    assert_eq!(
        page(remote).await,
        (title.to_owned(), json!({ "uc.device": devices }))
    );
    answer(remote, json!({ "uc.device": chosen })).await;
}

/// Answers the pairing with the right PIN.
async fn paired(remote: &mut RemoteSimulator) {
    assert_eq!(page(remote).await.0, "Pairing");
    answer(remote, json!({ "pin": "1234" })).await;
}

/// Answers the settings page `connection` with the values a TV has.
async fn settings_kept(remote: &mut RemoteSimulator) {
    connection(remote, "1").await;
}

/// Answers the settings page `connection` with the volume step.
async fn connection(remote: &mut RemoteSimulator, volume_step: &str) {
    assert_eq!(page(remote).await.0, "Connection");
    let values = json!({ "volume_step": volume_step, "port": "8080" });
    answer(remote, values).await;
}

async fn result(remote: &mut RemoteSimulator) -> Value {
    let event = setup_event(remote).await;
    assert_eq!(event["event_type"], "STOP", "{event}");
    let error = event.get("error").cloned().unwrap_or(Value::Null);
    json!([event["state"], error])
}

/// Aborts the setup, and waits until the driver has seen it.
async fn abort(remote: &mut RemoteSimulator) {
    let none = Some(json!({ "error": "NONE" }));
    remote.send_event("abort_driver_setup", none).await.unwrap();
    remote.request("get_driver_version", None).await.unwrap();
}

const OK: &str = r#"["OK",null]"#;

#[tokio::test]
async fn a_first_setup_finds_pairs_and_stores_a_device() {
    // What is stored from an earlier installation is replaced once a device is paired.
    let mut setup = setup_with(&[tv("9")]).await;
    let mut remote = setup.remote().await;
    start(&mut remote, false).await;

    // No page before the search: the choice of the found TVs comes first.
    let (title, fields) = page(&mut remote).await;
    assert_eq!(title, "Select your device");
    assert_eq!(fields, json!({ "uc.choice": ["1", "2"] }));
    answer(&mut remote, json!({ "uc.choice": "2" })).await;

    // The questions of the driver.
    assert_eq!(page(&mut remote).await.0, "Pairing");
    answer(&mut remote, json!({ "pin": "0000" })).await;
    // The same form again, with the message.
    assert_eq!(
        rejected_page(&mut remote).await,
        ("Pairing".to_owned(), json!("Wrong PIN"))
    );
    setup.no_change().await;
    answer(&mut remote, json!({ "pin": "1234" })).await;
    settings_kept(&mut remote).await;

    assert_eq!(result(&mut remote).await.to_string(), OK);
    assert_eq!(setup.change().await, DeviceChange::Removed(tv("9")));
    assert_eq!(setup.change().await, DeviceChange::Added(tv("2")));
    assert_eq!(
        setup.tvs.calls(),
        ["discover all", "pair 2", "apply connection 2"]
    );
    assert_eq!(setup.devices.all(), [tv("2")]);
}

#[tokio::test]
async fn a_device_at_an_address_is_paired_without_a_choice() {
    let mut setup = setup_with(&[]).await;
    let mut remote = setup.remote().await;
    start_at(&mut remote, " 10.0.0.3 ").await;
    paired(&mut remote).await;
    settings_kept(&mut remote).await;
    assert_eq!(result(&mut remote).await.to_string(), OK);
    assert_eq!(setup.change().await, DeviceChange::Added(tv("3")));
    assert_eq!(
        setup.tvs.calls(),
        ["discover 10.0.0.3", "pair 3", "apply connection 3"]
    );
}

#[tokio::test]
async fn nothing_found_at_an_address_shows_the_address_page_again() {
    let mut setup = setup_with(&[tv("3")]).await;
    let mut remote = setup.remote().await;
    start_at(&mut remote, "10.0.0.77").await;
    assert_eq!(
        rejected_page(&mut remote).await,
        (
            "Address of the device".to_owned(),
            json!("No device was found.")
        )
    );
    setup.no_change().await;
    assert_eq!(setup.devices.all(), [tv("3")]);

    // The user corrects the address.
    answer(&mut remote, json!({ "uc.address": "10.0.0.3" })).await;
    paired(&mut remote).await;
    settings_kept(&mut remote).await;
    assert_eq!(result(&mut remote).await.to_string(), OK);
    assert_eq!(
        setup.tvs.calls(),
        [
            "discover 10.0.0.77",
            "discover 10.0.0.3",
            "pair 3",
            "apply connection 3",
            // A first setup that pairs the configured device again.
            "merge 10.0.0.3"
        ]
    );
}

#[tokio::test]
async fn a_wrong_or_empty_address_shows_the_address_page_again() {
    let mut setup = setup_with(&[]).await;
    let mut remote = setup.remote().await;
    start_at(&mut remote, "tv.local").await;
    assert_eq!(
        rejected_page(&mut remote).await,
        (
            "Address of the device".to_owned(),
            json!("Not an IP address")
        )
    );
    answer(&mut remote, json!({ "uc.address": "  " })).await;
    assert_eq!(
        rejected_page(&mut remote).await,
        (
            "Address of the device".to_owned(),
            json!("Enter the address of the device.")
        )
    );
    setup.no_change().await;
    assert_eq!(setup.tvs.calls(), ["discover tv.local"]);
}

#[tokio::test]
async fn nothing_found_says_how_to_make_the_device_findable_and_searches_again() {
    let empty = TvSetup {
        empty_network: true,
        ..TvSetup::default()
    };
    let mut setup = setup_with_flow(&[], empty, |flow| flow).await;
    let mut remote = setup.remote().await;
    start(&mut remote, false).await;
    let event = setup_event(&mut remote).await;
    let page = &event["require_user_action"]["confirmation"];
    assert_eq!(page["title"]["en"], "No device found", "{event}");
    assert!(
        page["message1"]["en"]
            .as_str()
            .unwrap()
            .contains("same network"),
        "{event}"
    );
    assert_eq!(event["error_message"]["en"], "No device was found.");
    setup.no_change().await;

    // Next searches again.
    confirm(&mut remote).await;
    assert_eq!(setup_event(&mut remote).await["state"], "WAIT_USER_ACTION");
    assert_eq!(setup.tvs.calls(), ["discover all", "discover all"]);
    // Declined: the setup ends.
    let data = json!({ "confirm": false });
    remote
        .request("set_driver_user_data", Some(data))
        .await
        .unwrap();
    assert_eq!(result(&mut remote).await[0], "ERROR");
}

#[tokio::test]
async fn a_pre_search_page_comes_before_the_search_and_again_after_nothing_found() {
    let tvs = TvSetup {
        search_page: true,
        ..TvSetup::default()
    };
    let mut setup = setup_with_flow(&[], tvs, |flow| flow).await;
    let mut remote = setup.remote().await;
    start(&mut remote, false).await;
    assert_eq!(
        page(&mut remote).await,
        ("Region".to_owned(), json!({ "first": null }))
    );
    answer(&mut remote, json!({ "first": "none" })).await;
    assert_eq!(
        rejected_page(&mut remote).await,
        ("Region".to_owned(), json!("No device was found."))
    );
    answer(&mut remote, json!({ "first": "eu" })).await;
    assert_eq!(
        page(&mut remote).await,
        (
            "Select your device".to_owned(),
            json!({ "uc.choice": ["1", "2"] })
        )
    );
    answer(&mut remote, json!({ "uc.choice": "1" })).await;
    paired(&mut remote).await;
    settings_kept(&mut remote).await;
    assert_eq!(result(&mut remote).await.to_string(), OK);
    assert_eq!(setup.change().await, DeviceChange::Added(tv("1")));
    assert_eq!(
        setup.tvs.calls(),
        [
            "discover all",
            "search first none",
            "discover all",
            "search first eu",
            "pair 1",
            "pair first eu",
            "apply connection 1"
        ]
    );

    // On the address page of the advanced setup, its fields follow the address.
    start_advanced(&mut remote, true).await;
    assert_eq!(page(&mut remote).await.0, "Configuration mode");
    answer(&mut remote, json!({ "uc.action": "add" })).await;
    assert_eq!(
        page(&mut remote).await,
        (
            "Advanced setup".to_owned(),
            json!({ "uc.mode": ["search", "address"] })
        )
    );
    answer(&mut remote, json!({ "uc.mode": "address" })).await;
    assert_eq!(
        page(&mut remote).await,
        (
            "Address of the device".to_owned(),
            json!({ "uc.info": null, "uc.address": null, "first": null })
        )
    );
    abort(&mut remote).await;
    // Adding: the driver knows it.
    start(&mut remote, true).await;
    page(&mut remote).await;
    answer(&mut remote, json!({ "uc.action": "add" })).await;
    assert_eq!(page(&mut remote).await.0, "Region of the new TV");
}

#[tokio::test]
async fn an_own_address_field_of_the_pre_search_page_stays_the_driver_s() {
    let tvs = TvSetup {
        search_page: true,
        own_address: true,
        empty_network: true,
        ..TvSetup::default()
    };
    let mut setup = setup_with_flow(&[], tvs, |flow| flow).await;
    let mut remote = setup.remote().await;

    // The normal path: the driver's field is no address of the library, and nothing found
    // shows the driver's page again.
    start(&mut remote, false).await;
    assert_eq!(
        page(&mut remote).await,
        (
            "Region".to_owned(),
            json!({ "first": null, "address": null })
        )
    );
    answer(&mut remote, json!({ "first": "eu", "address": "10.0.0.3" })).await;
    assert_eq!(
        rejected_page(&mut remote).await,
        ("Region".to_owned(), json!("No device was found."))
    );
    assert_eq!(setup.tvs.calls(), ["discover all", "search first eu"]);
    abort(&mut remote).await;

    // The address page has the library's address, and the driver leaves its own out there.
    start_advanced(&mut remote, false).await;
    assert_eq!(page(&mut remote).await.0, "Advanced setup");
    answer(&mut remote, json!({ "uc.mode": "address" })).await;
    assert_eq!(
        page(&mut remote).await,
        (
            "Address of the device".to_owned(),
            json!({ "uc.info": null, "uc.address": null, "first": null })
        )
    );
    answer(
        &mut remote,
        json!({ "uc.address": "10.0.0.3", "first": "eu" }),
    )
    .await;
    paired(&mut remote).await;
    settings_kept(&mut remote).await;
    assert_eq!(result(&mut remote).await.to_string(), OK);
    assert_eq!(setup.change().await, DeviceChange::Added(tv("3")));
}

#[tokio::test]
async fn the_settings_pages_follow_the_pairing() {
    // TV 4 has zones: both pages.
    let mut setup = setup_with(&[]).await;
    let mut remote = setup.remote().await;
    start_at(&mut remote, "10.0.0.4").await;
    paired(&mut remote).await;
    connection(&mut remote, "3").await;
    let (title, fields) = page(&mut remote).await;
    assert_eq!(title, "Zones");
    assert_eq!(fields, json!({ "zones": null }));
    setup.no_change().await;
    answer(&mut remote, json!({ "zones": "3" })).await;
    assert_eq!(result(&mut remote).await.to_string(), OK);
    let four = Tv {
        volume_step: 3,
        zones: 3,
        ..tv("4")
    };
    assert_eq!(setup.change().await, DeviceChange::Added(four));
    assert_eq!(
        setup.tvs.calls(),
        [
            "discover 10.0.0.4",
            "pair 4",
            "apply connection 4",
            "apply zones 4"
        ]
    );

    // TV 3 has no zones: the page is skipped.
    start_at(&mut remote, "10.0.0.3").await;
    paired(&mut remote).await;
    connection(&mut remote, "2").await;
    assert_eq!(result(&mut remote).await.to_string(), OK);
    let three = Tv {
        volume_step: 2,
        ..tv("3")
    };
    assert_eq!(setup.devices.all(), [three]);
}

#[tokio::test]
async fn invalid_settings_are_asked_again() {
    let mut setup = setup_with(&[]).await;
    let mut remote = setup.remote().await;
    start_at(&mut remote, "10.0.0.3").await;
    paired(&mut remote).await;
    assert_eq!(page(&mut remote).await.0, "Connection");
    answer(&mut remote, json!({ "volume_step": "1", "port": "70000" })).await;
    assert_eq!(
        rejected_page(&mut remote).await,
        ("Connection".to_owned(), json!("Not a port"))
    );
    setup.no_change().await;
    answer(&mut remote, json!({ "volume_step": "1", "port": "8080" })).await;
    assert_eq!(result(&mut remote).await.to_string(), OK);
    assert_eq!(setup.change().await, DeviceChange::Added(tv("3")));
}

#[tokio::test]
async fn a_field_of_the_choice_page_reaches_the_pairing() {
    let mut setup = setup_with_flow(&[], TvSetup::default(), |flow| {
        flow.choice_field(Field::checkbox("volume", "Control the volume", false))
    })
    .await;
    let mut remote = setup.remote().await;
    start(&mut remote, false).await;
    assert_eq!(
        page(&mut remote).await.1,
        json!({ "uc.choice": ["1", "2"], "volume": null })
    );
    answer(&mut remote, json!({ "uc.choice": "2", "volume": "true" })).await;
    paired(&mut remote).await;
    settings_kept(&mut remote).await;
    assert_eq!(result(&mut remote).await.to_string(), OK);
    assert_eq!(
        setup.tvs.calls(),
        ["discover all", "pair 2 volume", "apply connection 2"]
    );
    setup.change().await;

    // With a field, the choice is shown for the one device at an address too.
    start_at(&mut remote, "10.0.0.3").await;
    assert_eq!(
        page(&mut remote).await.1,
        json!({ "uc.choice": ["3"], "volume": null })
    );
}

#[tokio::test]
async fn a_reconfiguration_adds_a_device_that_is_not_configured() {
    let mut setup = setup_with(&[tv("1")]).await;
    let mut remote = setup.remote().await;
    start(&mut remote, true).await;

    let (title, fields) = page(&mut remote).await;
    assert_eq!(title, "Configuration mode");
    // The own actions after those of the library.
    assert_eq!(
        fields,
        json!({
            "uc.action": ["configure", "add", "remove", "reset", "repair", "info"]
        })
    );
    // A normal setup searches at once.
    answer(&mut remote, json!({ "uc.action": "add" })).await;
    // The configured TV 1 is not offered again.
    assert_eq!(page(&mut remote).await.1, json!({ "uc.choice": ["2"] }));
    answer(&mut remote, json!({ "uc.choice": "2" })).await;
    paired(&mut remote).await;
    settings_kept(&mut remote).await;
    assert_eq!(result(&mut remote).await.to_string(), OK);
    assert_eq!(setup.change().await, DeviceChange::Added(tv("2")));
    assert_eq!(setup.devices.all(), [tv("1"), tv("2")]);

    // The address of a configured device: the address page again, which names it.
    menu_at(&mut remote, "add", "10.0.0.1").await;
    assert_eq!(
        rejected_page(&mut remote).await,
        (
            "Address of the device".to_owned(),
            json!("This device is configured already as TV 1.")
        )
    );
    abort(&mut remote).await;
    // A search that finds only configured ones: the help page with the message.
    start(&mut remote, true).await;
    assert_eq!(page(&mut remote).await.0, "Configuration mode");
    answer(&mut remote, json!({ "uc.action": "add" })).await;
    let event = setup_event(&mut remote).await;
    let help = &event["require_user_action"]["confirmation"];
    assert_eq!(help["title"]["en"], "No new device found");
    assert!(
        help["message1"]["en"]
            .as_str()
            .unwrap()
            .starts_with("The devices found are set up already."),
        "{event}"
    );
    assert_eq!(
        event["error_message"]["en"],
        "The devices found are configured already."
    );
    abort(&mut remote).await;

    // The driver pairs the chosen device as one that is configured.
    menu_at(&mut remote, "add", "10.0.0.3").await;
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

    // Configure: the settings pages, then the device with its new values.
    start(&mut remote, true).await;
    assert_eq!(page(&mut remote).await.0, "Configuration mode");
    answer(&mut remote, json!({ "uc.action": "configure" })).await;
    device(&mut remote, "Configure a device", json!(["1", "2"]), "2").await;
    connection(&mut remote, "5").await;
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
    assert_eq!(setup.tvs.calls(), ["apply connection 2", "merge 10.0.0.2"]);

    // A device that is not in the list, and an action that is not.
    start(&mut remote, true).await;
    assert_eq!(page(&mut remote).await.0, "Configuration mode");
    answer(&mut remote, json!({ "uc.action": "remove" })).await;
    device(&mut remote, "Remove a device", json!(["1", "2"]), "9").await;
    assert_eq!(result(&mut remote).await[0], "ERROR");
    start(&mut remote, true).await;
    assert_eq!(page(&mut remote).await.0, "Configuration mode");
    answer(&mut remote, json!({ "uc.action": "unknown" })).await;
    assert_eq!(result(&mut remote).await[0], "ERROR");
    setup.no_change().await;

    // Remove.
    start(&mut remote, true).await;
    assert_eq!(page(&mut remote).await.0, "Configuration mode");
    answer(&mut remote, json!({ "uc.action": "remove" })).await;
    device(&mut remote, "Remove a device", json!(["1", "2"]), "1").await;
    assert_eq!(result(&mut remote).await.to_string(), OK);
    assert_eq!(setup.change().await, DeviceChange::Removed(tv("1")));

    // Reset: a first setup, whose device replaces the list.
    start(&mut remote, true).await;
    assert_eq!(page(&mut remote).await.0, "Configuration mode");
    answer(&mut remote, json!({ "uc.action": "reset" })).await;
    assert_eq!(
        page(&mut remote).await.1,
        json!({ "uc.choice": ["1", "2"] })
    );
    setup.no_change().await;
    answer(&mut remote, json!({ "uc.choice": "1" })).await;
    paired(&mut remote).await;
    settings_kept(&mut remote).await;
    assert_eq!(result(&mut remote).await.to_string(), OK);
    assert_eq!(setup.change().await, DeviceChange::Removed(louder));
    assert_eq!(setup.change().await, DeviceChange::Added(tv("1")));

    // With no device, the menu offers to add one.
    setup.devices.clear().await.unwrap();
    start(&mut remote, true).await;
    assert_eq!(
        page(&mut remote).await.1,
        json!({ "uc.action": ["add", "info"] })
    );
}

#[tokio::test]
async fn a_driver_without_settings_offers_no_configure() {
    let plain = TvSetup {
        settings: false,
        ..TvSetup::default()
    };
    let mut setup = setup_with_flow(&[tv("1")], plain, |flow| flow).await;
    let mut remote = setup.remote().await;
    start(&mut remote, true).await;
    assert_eq!(
        page(&mut remote).await.1["uc.action"],
        json!(["add", "remove", "reset", "repair", "info"])
    );

    // `configure` all the same: not in the list.
    answer(&mut remote, json!({ "uc.action": "configure" })).await;
    assert_eq!(result(&mut remote).await[0], "ERROR");
    setup.no_change().await;
}

#[tokio::test]
async fn configure_offers_the_devices_with_settings() {
    // TV 2 has no port and so no settings.
    let plain = Tv { port: 0, ..tv("2") };
    let mut setup = setup_with(&[tv("1"), plain.clone(), tv("3")]).await;
    let mut remote = setup.remote().await;
    start(&mut remote, true).await;
    assert_eq!(page(&mut remote).await.0, "Configuration mode");
    answer(&mut remote, json!({ "uc.action": "configure" })).await;
    device(&mut remote, "Configure a device", json!(["1", "3"]), "3").await;
    abort(&mut remote).await;

    // The one device with settings needs no device page.
    setup.devices.replace(vec![tv("1"), plain]).await.unwrap();
    setup.change().await;
    start(&mut remote, true).await;
    assert_eq!(page(&mut remote).await.0, "Configuration mode");
    answer(&mut remote, json!({ "uc.action": "configure" })).await;
    connection(&mut remote, "3").await;
    assert_eq!(result(&mut remote).await.to_string(), OK);
    let changed = Tv {
        volume_step: 3,
        ..tv("1")
    };
    assert_eq!(
        setup.change().await,
        DeviceChange::Updated {
            old: tv("1"),
            new: changed
        }
    );
}

#[tokio::test]
async fn what_the_driver_stores_during_the_settings_is_kept() {
    let mut setup = setup_with(&[tv("1")]).await;
    let mut remote = setup.remote().await;
    start(&mut remote, true).await;
    assert_eq!(page(&mut remote).await.0, "Configuration mode");
    answer(&mut remote, json!({ "uc.action": "configure" })).await;
    assert_eq!(page(&mut remote).await.0, "Connection");
    // The running driver learns a new address while the user answers.
    let moved = |tv: &mut Tv| tv.address = "10.0.0.99".into();
    assert!(setup.devices.update("1", moved).await.unwrap());
    setup.change().await;
    answer(&mut remote, json!({ "volume_step": "3", "port": "8080" })).await;
    assert_eq!(result(&mut remote).await.to_string(), OK);

    let mut expected = tv("1");
    moved(&mut expected);
    let old = expected.clone();
    expected.volume_step = 3;
    assert_eq!(
        setup.change().await,
        DeviceChange::Updated { old, new: expected }
    );
    // `merge` got the device as the setup took it.
    assert!(setup.tvs.calls().contains(&"merge 10.0.0.1".to_owned()));
}

#[tokio::test]
async fn a_value_the_setup_and_the_driver_both_change_is_the_setup_s() {
    let mut setup = setup_with(&[tv("1")]).await;
    let mut remote = setup.remote().await;
    start(&mut remote, true).await;
    assert_eq!(page(&mut remote).await.0, "Configuration mode");
    answer(&mut remote, json!({ "uc.action": "configure" })).await;
    assert_eq!(page(&mut remote).await.0, "Connection");
    // The driver learns an address; the settings page sets another one (volume step 6).
    let moved = |tv: &mut Tv| tv.address = "10.0.0.99".into();
    assert!(setup.devices.update("1", moved).await.unwrap());
    setup.change().await;
    answer(&mut remote, json!({ "volume_step": "6", "port": "8080" })).await;
    assert_eq!(result(&mut remote).await.to_string(), OK);

    let mut old = tv("1");
    moved(&mut old);
    let new = Tv {
        address: "10.0.0.66".into(),
        volume_step: 6,
        ..tv("1")
    };
    assert_eq!(setup.change().await, DeviceChange::Updated { old, new });
}

#[tokio::test]
async fn an_own_action_without_a_device_merges_with_the_device_before() {
    let actions = vec![MenuAction::new("move", "Move TV 1")];
    let mut setup = setup_with_flow(&[tv("1")], TvSetup::with_actions(actions), |f| f).await;
    let mut remote = setup.remote().await;
    start(&mut remote, true).await;
    assert_eq!(page(&mut remote).await.0, "Configuration mode");
    answer(&mut remote, json!({ "uc.action": "move" })).await;
    assert_eq!(result(&mut remote).await.to_string(), OK);

    // The action changed the address: `before` is the stored device, so the action wins.
    let new = Tv {
        address: "10.0.0.77".into(),
        ..tv("1")
    };
    assert_eq!(
        setup.change().await,
        DeviceChange::Updated { old: tv("1"), new }
    );
    assert_eq!(setup.tvs.calls(), ["move none", "merge 10.0.0.1"]);
}

#[tokio::test]
async fn what_the_driver_stores_during_a_reset_is_kept_for_a_device_paired_again() {
    let mut setup = setup_with(&[tv("1")]).await;
    let mut remote = setup.remote().await;
    start(&mut remote, true).await;
    assert_eq!(page(&mut remote).await.0, "Configuration mode");
    answer(&mut remote, json!({ "uc.action": "reset" })).await;
    assert_eq!(
        page(&mut remote).await.1,
        json!({ "uc.choice": ["1", "2"] })
    );
    answer(&mut remote, json!({ "uc.choice": "1" })).await;
    assert_eq!(page(&mut remote).await.0, "Pairing");
    // The running driver learns a new address of the configured device while it is paired.
    let moved = |tv: &mut Tv| tv.address = "10.0.0.99".into();
    assert!(setup.devices.update("1", moved).await.unwrap());
    setup.change().await;
    setup.tvs.calls();
    answer(&mut remote, json!({ "pin": "1234" })).await;
    connection(&mut remote, "3").await;
    assert_eq!(result(&mut remote).await.to_string(), OK);

    let mut expected = tv("1");
    moved(&mut expected);
    let old = expected.clone();
    expected.volume_step = 3;
    assert_eq!(
        setup.change().await,
        DeviceChange::Updated { old, new: expected }
    );
    let calls = setup.tvs.calls();
    assert_eq!(
        calls.last().map(String::as_str),
        Some("merge 10.0.0.1"),
        "{calls:?}"
    );
}

#[tokio::test]
async fn the_menu_selects_configure_or_add() {
    let selected = |event: Value| event["require_user_action"]["input"]["settings"][0].clone();
    let mut setup = setup_with(&[tv("1")]).await;
    let mut remote = setup.remote().await;
    start(&mut remote, true).await;
    let action = selected(setup_event(&mut remote).await);
    assert_eq!(action["id"], "uc.action");
    assert_eq!(action["field"]["dropdown"]["value"], "configure");
    abort(&mut remote).await;

    // Without a device to configure, adding one.
    setup.devices.clear().await.unwrap();
    setup.change().await;
    start(&mut remote, true).await;
    let action = selected(setup_event(&mut remote).await);
    assert_eq!(action["field"]["dropdown"]["value"], "add");
}

#[tokio::test]
async fn a_device_changed_to_another_id_takes_the_place_of_the_chosen_one() {
    let mut setup = setup_with(&[tv("1"), tv("2"), tv("3")]).await;
    let mut remote = setup.remote().await;
    let configure = async |remote: &mut RemoteSimulator, step: &str| {
        start(remote, true).await;
        assert_eq!(page(remote).await.0, "Configuration mode");
        answer(remote, json!({ "uc.action": "configure" })).await;
        device(remote, "Configure a device", json!(["1", "2", "3"]), "2").await;
        connection(remote, step).await;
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

/// The items of the dropdown of the next page, with their labels, and its value.
async fn dropdown(remote: &mut RemoteSimulator) -> (Value, Value) {
    let event = setup_event(remote).await;
    let dropdown = &event["require_user_action"]["input"]["settings"][0]["field"]["dropdown"];
    let items = dropdown["items"].as_array().unwrap();
    let labels = items.iter().map(|item| json!([item["id"], item["label"]]));
    (labels.collect(), dropdown["value"].clone())
}

#[tokio::test]
async fn a_device_that_needs_attention_is_marked() {
    let tvs = TvSetup {
        unpaired: vec!["2".into()],
        ..TvSetup::default()
    };
    let mut setup = setup_with_flow(&[tv("1"), tv("2")], tvs, |flow| flow).await;
    let mut remote = setup.remote().await;
    let marked = json!([
        ["1", { "en": "TV 1 (1)" }],
        ["2", { "en": "! TV 2 (2): Pair again", "de": "! TV 2 (2): Erneut koppeln" }],
    ]);

    // An own action for a device: the marked TV shows its reason and is preselected.
    start(&mut remote, true).await;
    assert_eq!(page(&mut remote).await.0, "Configuration mode");
    answer(&mut remote, json!({ "uc.action": "repair" })).await;
    assert_eq!(dropdown(&mut remote).await, (marked.clone(), json!("2")));
    abort(&mut remote).await;

    // Configuring or removing: marked, but the first TV stays selected.
    start(&mut remote, true).await;
    assert_eq!(page(&mut remote).await.0, "Configuration mode");
    answer(&mut remote, json!({ "uc.action": "remove" })).await;
    assert_eq!(dropdown(&mut remote).await, (marked, json!("1")));
    abort(&mut remote).await;
    setup.no_change().await;
}

#[tokio::test]
async fn the_menu_runs_the_own_actions_of_the_driver() {
    let mut setup = setup_with(&[tv("1"), tv("2")]).await;
    let mut remote = setup.remote().await;

    // Pair again: the device the driver returns takes the place of the chosen one.
    start(&mut remote, true).await;
    assert_eq!(page(&mut remote).await.0, "Configuration mode");
    answer(&mut remote, json!({ "uc.action": "repair" })).await;
    device(&mut remote, "Pair again", json!(["1", "2"]), "2").await;
    paired(&mut remote).await;
    assert_eq!(result(&mut remote).await.to_string(), OK);
    let repaired = Tv {
        name: "TV 2 (paired again)".into(),
        ..tv("2")
    };
    assert_eq!(
        setup.change().await,
        DeviceChange::Updated {
            old: tv("2"),
            new: repaired.clone()
        }
    );
    assert_eq!(setup.tvs.calls(), ["repair 2", "pair 2", "merge 10.0.0.2"]);

    // An action without a device and without a change: no device page.
    start(&mut remote, true).await;
    assert_eq!(page(&mut remote).await.0, "Configuration mode");
    answer(&mut remote, json!({ "uc.action": "info" })).await;
    let event = setup_event(&mut remote).await;
    let title = &event["require_user_action"]["confirmation"]["title"]["en"];
    assert_eq!(title, "Information");
    confirm(&mut remote).await;
    assert_eq!(result(&mut remote).await.to_string(), OK);
    setup.no_change().await;
    assert_eq!(setup.tvs.calls(), ["info none"]);
    assert_eq!(setup.devices.all(), [tv("1"), repaired]);
}

#[tokio::test]
async fn a_single_device_has_no_choice_in_the_menu() {
    let mut setup =
        setup_with_flow(&[tv("1")], TvSetup::default(), |flow| flow.single_device()).await;
    let mut remote = setup.remote().await;
    start(&mut remote, true).await;
    assert_eq!(
        page(&mut remote).await.1,
        json!({ "uc.action": ["configure", "reset", "repair", "info"] })
    );
    // Configure gets the one device.
    answer(&mut remote, json!({ "uc.action": "configure" })).await;
    connection(&mut remote, "4").await;
    assert_eq!(result(&mut remote).await.to_string(), OK);
    let changed = Tv {
        volume_step: 4,
        ..tv("1")
    };
    assert_eq!(
        setup.change().await,
        DeviceChange::Updated {
            old: tv("1"),
            new: changed
        }
    );
}

#[tokio::test]
async fn several_devices_are_set_up_at_once() {
    let mut setup =
        setup_with_flow(&[tv("9")], TvSetup::default(), |flow| flow.select_many()).await;
    let mut remote = setup.remote().await;
    let choose = async |remote: &mut RemoteSimulator| {
        start_at(remote, "speakers").await;
        let (title, fields) = page(remote).await;
        assert_eq!(title, "Select your device");
        assert_eq!(
            fields,
            json!({ "uc.choice.1": null, "uc.choice.2": null, "uc.choice.5": null })
        );
    };

    // None chosen: the page again.
    choose(&mut remote).await;
    answer(&mut remote, json!({ "uc.choice.1": "false" })).await;
    assert_eq!(
        rejected_page(&mut remote).await,
        (
            "Select your device".to_owned(),
            json!("Select at least one device.")
        )
    );

    // The second pairing fails: neither is stored.
    let two = json!({ "uc.choice.1": "true", "uc.choice.2": "false", "uc.choice.5": "true" });
    answer(&mut remote, two.clone()).await;
    paired(&mut remote).await;
    settings_kept(&mut remote).await;
    assert_eq!(page(&mut remote).await.0, "Pairing");
    answer(&mut remote, json!({ "pin": "fail" })).await;
    assert_eq!(result(&mut remote).await[1], "AUTHORIZATION_ERROR");
    setup.no_change().await;
    setup.tvs.calls();

    // Both paired: stored in one write, in place of the devices of before.
    choose(&mut remote).await;
    answer(&mut remote, two).await;
    paired(&mut remote).await;
    settings_kept(&mut remote).await;
    paired(&mut remote).await;
    settings_kept(&mut remote).await;
    assert_eq!(result(&mut remote).await.to_string(), OK);
    assert_eq!(setup.change().await, DeviceChange::Removed(tv("9")));
    assert_eq!(setup.change().await, DeviceChange::Added(tv("1")));
    assert_eq!(setup.change().await, DeviceChange::Added(tv("5")));
    assert_eq!(setup.devices.all(), [tv("1"), tv("5")]);
    assert_eq!(
        setup.tvs.calls(),
        [
            "discover speakers",
            "pair 1",
            "apply connection 1",
            "pair 5",
            "apply connection 5"
        ]
    );
}

/// The page of the restore: the text of its field `config`, and the English error it shows.
async fn backup_page(remote: &mut RemoteSimulator) -> (String, Value) {
    text_page(remote, "Restore a backup", "Backup").await
}

/// The page of the backup or the restore, by its title and the label of its text field.
async fn text_page(remote: &mut RemoteSimulator, title: &str, label: &str) -> (String, Value) {
    let event = setup_event(remote).await;
    assert_eq!(event["state"], "WAIT_USER_ACTION", "{event}");
    let input = &event["require_user_action"]["input"];
    assert_eq!(input["title"]["en"], title);
    let settings = input["settings"].as_array().unwrap();
    let ids: Vec<&Value> = settings.iter().map(|field| &field["id"]).collect();
    assert_eq!(ids, [&json!("uc.info"), &json!("uc.config")]);
    assert_eq!(settings[1]["label"]["en"], label);
    let text = settings[1]["field"]["textarea"]["value"].as_str().unwrap();
    (text.to_owned(), event["error_message"]["en"].clone())
}

/// Opens the backup from the menu of the advanced setup: the text of the devices.
async fn open_backup(remote: &mut RemoteSimulator) -> String {
    start_advanced(remote, true).await;
    assert_eq!(page(remote).await.0, "Configuration mode");
    answer(remote, json!({ "uc.action": "backup" })).await;
    let (text, error) = text_page(remote, "Backup", "Configured devices").await;
    assert_eq!(error, Value::Null);
    text
}

/// Opens the restore from the menu of the advanced setup, with an empty text.
async fn open_restore(remote: &mut RemoteSimulator) {
    start_advanced(remote, true).await;
    assert_eq!(page(remote).await.0, "Configuration mode");
    answer(remote, json!({ "uc.action": "restore" })).await;
    assert_eq!(backup_page(remote).await, (String::new(), Value::Null));
}

#[tokio::test]
async fn the_devices_are_backed_up_and_restored() {
    let mut setup = setup_with(&[tv("1"), tv("2")]).await;
    let mut remote = setup.remote().await;

    // Backup and restore are in the menu of the advanced setup only.
    start(&mut remote, true).await;
    let (_, menu) = page(&mut remote).await;
    assert_eq!(
        menu,
        json!({ "uc.action": ["configure", "add", "remove", "reset", "repair", "info"] })
    );
    abort(&mut remote).await;
    start_advanced(&mut remote, true).await;
    let (_, menu) = page(&mut remote).await;
    assert_eq!(
        menu,
        json!({ "uc.action": [
            "configure", "add", "remove", "reset", "backup", "restore", "repair", "info"
        ] })
    );
    abort(&mut remote).await;

    // The backup: the devices as the store keeps them. A text sent back changes nothing,
    // also a changed one: the restore restores.
    let text = open_backup(&mut remote).await;
    let backup: Vec<Tv> = serde_json::from_str(&text).unwrap();
    assert_eq!(backup, [tv("1"), tv("2")]);
    answer(&mut remote, json!({ "uc.config": text })).await;
    assert_eq!(result(&mut remote).await.to_string(), OK);
    open_backup(&mut remote).await;
    answer(&mut remote, json!({ "uc.config": "[]" })).await;
    assert_eq!(result(&mut remote).await.to_string(), OK);
    setup.no_change().await;

    // The same backup restored changes nothing.
    open_restore(&mut remote).await;
    answer(
        &mut remote,
        json!({ "uc.config": serde_json::to_string(&backup).unwrap() }),
    )
    .await;
    assert_eq!(result(&mut remote).await.to_string(), OK);
    setup.no_change().await;

    // A restore replaces all devices. A backup of an older version, without `volume_step`,
    // is read as the store reads its file.
    open_restore(&mut remote).await;
    let restored = r#"[{ "id": "3", "name": "TV 3", "address": "10.0.0.3" }, "#.to_owned()
        + &serde_json::to_string(&tv("2")).unwrap()
        + "]";
    answer(&mut remote, json!({ "uc.config": restored })).await;
    assert_eq!(result(&mut remote).await.to_string(), OK);
    let three = Tv {
        volume_step: 0,
        port: 0,
        ..tv("3")
    };
    assert_eq!(setup.change().await, DeviceChange::Removed(tv("1")));
    assert_eq!(setup.change().await, DeviceChange::Added(three.clone()));
    setup.no_change().await;
    assert_eq!(setup.devices.all(), [three, tv("2")]);
}

#[tokio::test]
async fn a_first_advanced_setup_restores_a_backup() {
    let mut setup = setup_with(&[]).await;
    let mut remote = setup.remote().await;

    // The advanced page offers the restore.
    start_advanced(&mut remote, false).await;
    let event = setup_event(&mut remote).await;
    assert_eq!(
        fields(&event),
        (
            "Advanced setup".to_owned(),
            json!({ "uc.mode": ["search", "address", "restore"] })
        )
    );
    let mode = &event["require_user_action"]["input"]["settings"][0]["field"]["dropdown"];
    assert_eq!(mode["value"], "search");
    assert_eq!(mode["items"][2]["label"]["en"], "Restore a backup");

    // A restore shows the restore page empty, without a search; a text that is no backup is
    // refused on the same page.
    answer(&mut remote, json!({ "uc.mode": "restore" })).await;
    assert_eq!(backup_page(&mut remote).await, (String::new(), Value::Null));
    answer(&mut remote, json!({ "uc.config": "no backup" })).await;
    assert!(backup_page(&mut remote).await.1.is_string());

    let backup = serde_json::to_string(&[tv("1"), tv("2")]).unwrap();
    answer(&mut remote, json!({ "uc.config": backup })).await;
    assert_eq!(result(&mut remote).await.to_string(), OK);
    assert_eq!(setup.change().await, DeviceChange::Added(tv("1")));
    assert_eq!(setup.change().await, DeviceChange::Added(tv("2")));
    assert_eq!(setup.devices.all(), [tv("1"), tv("2")]);
    // No search, no pairing.
    assert!(setup.tvs.calls().is_empty(), "{:?}", setup.tvs.calls());

    // `search` searches the network.
    start_advanced(&mut remote, false).await;
    assert_eq!(page(&mut remote).await.0, "Advanced setup");
    answer(&mut remote, json!({ "uc.mode": "search" })).await;
    assert_eq!(page(&mut remote).await.0, "Select your device");
}

#[tokio::test]
async fn the_advanced_page_offers_only_what_applies() {
    // Adding a device restores no backup: search and address.
    let setup = setup_with(&[tv("1")]).await;
    let mut remote = setup.remote().await;
    start_advanced(&mut remote, true).await;
    page(&mut remote).await;
    answer(&mut remote, json!({ "uc.action": "add" })).await;
    assert_eq!(
        page(&mut remote).await.1,
        json!({ "uc.mode": ["search", "address"] })
    );
    abort(&mut remote).await;

    // Without an address entry: search and restore in a first setup; for `add` only the
    // search is left, and the page is skipped.
    let setup = setup_with_flow(&[tv("1")], TvSetup::default(), |flow| {
        flow.without_address_entry()
    })
    .await;
    let mut remote = setup.remote().await;
    start_advanced(&mut remote, false).await;
    assert_eq!(
        page(&mut remote).await.1,
        json!({ "uc.mode": ["search", "restore"] })
    );
    abort(&mut remote).await;
    start_advanced(&mut remote, true).await;
    page(&mut remote).await;
    answer(&mut remote, json!({ "uc.action": "add" })).await;
    assert_eq!(page(&mut remote).await.0, "Select your device");
}

#[tokio::test]
async fn removing_the_only_device_asks_for_it() {
    let mut setup = setup_with(&[tv("1")]).await;
    let mut remote = setup.remote().await;
    start(&mut remote, true).await;
    assert_eq!(page(&mut remote).await.0, "Configuration mode");
    answer(&mut remote, json!({ "uc.action": "remove" })).await;
    assert_eq!(
        page(&mut remote).await,
        ("Remove a device".to_owned(), json!({ "uc.device": ["1"] }))
    );
    setup.no_change().await;
    answer(&mut remote, json!({ "uc.device": "1" })).await;
    assert_eq!(result(&mut remote).await.to_string(), OK);
    assert_eq!(setup.change().await, DeviceChange::Removed(tv("1")));
}

#[tokio::test]
async fn a_text_that_is_not_a_backup_changes_nothing() {
    let mut setup = setup_with(&[tv("1")]).await;
    let mut remote = setup.remote().await;
    open_restore(&mut remote).await;

    // Not JSON: the page again, with the text and where it could not be read.
    let broken = "[{ \"id\": \"1\",\n  \"name\": secret }]";
    answer(&mut remote, json!({ "uc.config": broken })).await;
    let (text, error) = backup_page(&mut remote).await;
    assert_eq!(text, broken);
    assert_eq!(
        error,
        "This is not a backup of the devices of this driver (line 2, column 11)."
    );

    // JSON, but not a list of TVs; then an id twice.
    answer(&mut remote, json!({ "uc.config": r#"{ "devices": [] }"# })).await;
    assert!(
        backup_page(&mut remote)
            .await
            .1
            .as_str()
            .unwrap()
            .starts_with("This is not")
    );
    let twice = serde_json::to_string(&[tv("2"), tv("2")]).unwrap();
    answer(&mut remote, json!({ "uc.config": twice })).await;
    let (text, error) = backup_page(&mut remote).await;
    assert_eq!(text, twice);
    assert_eq!(error, "A device is in the backup more than once.");
    let no_id = serde_json::to_string(&[tv("2"), tv("")]).unwrap();
    answer(&mut remote, json!({ "uc.config": no_id })).await;
    assert_eq!(
        backup_page(&mut remote).await.1,
        "A device in the backup has no id."
    );
    setup.no_change().await;

    // An empty list is a backup: it removes all devices.
    answer(&mut remote, json!({ "uc.config": "[]" })).await;
    assert_eq!(result(&mut remote).await.to_string(), OK);
    assert_eq!(setup.change().await, DeviceChange::Removed(tv("1")));
}

#[tokio::test]
async fn a_backup_the_driver_refuses_changes_nothing() {
    let mut setup = setup_with(&[tv("1")]).await;
    let mut remote = setup.remote().await;
    open_restore(&mut remote).await;

    // Well-formed, but the driver cannot use it: the page again, with its message and the text.
    let refused = serde_json::to_string(&[tv("2"), Tv { port: 1, ..tv("3") }]).unwrap();
    answer(&mut remote, json!({ "uc.config": refused })).await;
    let (text, error) = backup_page(&mut remote).await;
    assert_eq!(text, refused);
    assert_eq!(error, "TV 3: the port is not valid.");
    setup.no_change().await;
    assert_eq!(setup.devices.all(), [tv("1")]);

    // A backup it accepts replaces the devices.
    let accepted = serde_json::to_string(&[tv("2")]).unwrap();
    answer(&mut remote, json!({ "uc.config": accepted })).await;
    assert_eq!(result(&mut remote).await.to_string(), OK);
    assert_eq!(setup.change().await, DeviceChange::Removed(tv("1")));
    assert_eq!(setup.change().await, DeviceChange::Added(tv("2")));
}

#[cfg(feature = "logging")]
#[tokio::test]
async fn the_log_level_is_overridden_and_set_back() {
    use ucr_integration::logging::{self, Level};

    // The override is kept in the configuration directory; what is there before stays.
    let file = ucr_integration::config::config_dir().join("log_level.json");
    let before = std::fs::read(&file).ok();
    let _ = std::fs::remove_file(&file);
    let log = logging::init_with_level(Level::Info).with_driver_targets(["device_setup"]);
    let setup = setup_with_flow(&[tv("1")], TvSetup::default(), |flow| {
        flow.with_log_level(log.clone())
    })
    .await;
    let mut remote = setup.remote().await;

    // Not in the menu of a normal setup.
    start(&mut remote, true).await;
    assert_eq!(
        page(&mut remote).await.1,
        json!({ "uc.action": ["configure", "add", "remove", "reset", "repair", "info"] })
    );
    abort(&mut remote).await;

    // The last action of the menu of the advanced setup; on its page the default is
    // selected.
    let open = async |remote: &mut RemoteSimulator| {
        start_advanced(remote, true).await;
        let (_, menu) = page(remote).await;
        assert_eq!(
            menu,
            json!({ "uc.action": [
                "configure", "add", "remove", "reset", "backup", "restore", "repair", "info",
                "log_level"
            ] })
        );
        answer(remote, json!({ "uc.action": "log_level" })).await;
        let event = setup_event(remote).await;
        assert_eq!(fields(&event).0, "Log level");
        event["require_user_action"]["input"]["settings"][1].clone()
    };
    let field = open(&mut remote).await;
    answer(&mut remote, json!({ "uc.log_level": "debug" })).await;
    assert_eq!(result(&mut remote).await.to_string(), OK);
    assert_eq!(field["id"], "uc.log_level");
    let dropdown = &field["field"]["dropdown"];
    assert_eq!(dropdown["value"], "default");
    assert_eq!(dropdown["items"][0]["label"]["en"], "Default (info)");
    assert_eq!(log.level(), Level::Debug);
    let kept = std::fs::read_to_string(&file);

    // Debug for the driver only: the item of its targets, kept as a filter.
    let field = open(&mut remote).await;
    assert_eq!(field["field"]["dropdown"]["value"], "debug");
    let items = &field["field"]["dropdown"]["items"];
    assert_eq!(items[6]["id"], "driver:debug");
    assert_eq!(items[6]["label"]["en"], "Debug for this driver only");
    // A value the page did not offer: the page again, and nothing changes.
    answer(&mut remote, json!({ "uc.log_level": "other=trace" })).await;
    assert_eq!(
        rejected_page(&mut remote).await,
        (
            "Log level".to_owned(),
            json!("This choice is not in the list.")
        )
    );
    answer(&mut remote, json!({ "uc.log_level": "driver:debug" })).await;
    assert_eq!(result(&mut remote).await.to_string(), OK);
    assert_eq!(
        log.overridden_filter().map(|filter| filter.to_string()),
        Some("device_setup=debug".to_owned())
    );
    assert_eq!(log.level(), Level::Info);
    let kept_filter = std::fs::read_to_string(&file);

    // Back to the default.
    let field = open(&mut remote).await;
    assert_eq!(field["field"]["dropdown"]["value"], "driver:debug");
    answer(&mut remote, json!({ "uc.log_level": "default" })).await;
    assert_eq!(result(&mut remote).await.to_string(), OK);
    assert_eq!(log.level(), Level::Info);
    assert_eq!(log.overridden_filter(), None);
    let gone = !file.exists();
    if let Some(before) = before {
        std::fs::write(&file, before).unwrap();
    }
    assert_eq!(kept.unwrap(), "\"debug\"");
    assert_eq!(kept_filter.unwrap(), "\"driver:debug\"");
    assert!(gone);
    assert_eq!(setup.devices.all(), [tv("1")]);
}

/// A driver with pages of the advanced setup.
fn expert_tvs() -> TvSetup {
    TvSetup {
        expert_pages: true,
        ..TvSetup::default()
    }
}

#[tokio::test]
async fn the_advanced_setup_adds_pages_and_reaches_the_driver() {
    let mut setup = setup_with_flow(&[], expert_tvs(), |flow| flow).await;
    let mut remote = setup.remote().await;

    // A first setup, ticked on the intro page.
    start_at(&mut remote, "10.0.0.3").await;
    paired(&mut remote).await;
    connection(&mut remote, "2").await;
    assert_eq!(page(&mut remote).await.0, "Advanced");
    answer(&mut remote, json!({ "wake": "true" })).await;
    assert_eq!(result(&mut remote).await.to_string(), OK);
    setup.change().await;
    assert_eq!(
        setup.tvs.calls(),
        [
            "discover 10.0.0.3",
            "search expert",
            "pair 3",
            "pair expert",
            "apply connection 3",
            "apply advanced 3"
        ]
    );

    // A later setup: ticked, the action has the advanced page.
    start_advanced(&mut remote, true).await;
    assert_eq!(page(&mut remote).await.0, "Configuration mode");
    answer(&mut remote, json!({ "uc.action": "configure" })).await;
    connection(&mut remote, "3").await;
    assert_eq!(page(&mut remote).await.0, "Advanced");
    answer(&mut remote, json!({ "wake": "false" })).await;
    assert_eq!(result(&mut remote).await.to_string(), OK);
    setup.change().await;
    setup.tvs.calls();

    // Not ticked: no page of the advanced setup.
    start(&mut remote, true).await;
    assert_eq!(page(&mut remote).await.0, "Configuration mode");
    answer(&mut remote, json!({ "uc.action": "configure" })).await;
    connection(&mut remote, "4").await;
    assert_eq!(result(&mut remote).await.to_string(), OK);
    setup.change().await;
    assert_eq!(setup.tvs.calls(), ["apply connection 3", "merge 10.0.0.3"]);
}

#[tokio::test]
async fn settings_only_in_the_advanced_setup_need_it_to_configure() {
    let tvs = TvSetup {
        expert_only: true,
        ..expert_tvs()
    };
    let mut setup = setup_with_flow(&[tv("1")], tvs, |flow| flow).await;
    let mut remote = setup.remote().await;
    // A normal setup has nothing to configure.
    start(&mut remote, true).await;
    assert_eq!(page(&mut remote).await.1["uc.action"][0], "add");
    abort(&mut remote).await;
    start_advanced(&mut remote, true).await;
    assert_eq!(page(&mut remote).await.1["uc.action"][0], "configure");
    answer(&mut remote, json!({ "uc.action": "configure" })).await;
    connection(&mut remote, "5").await;
    assert_eq!(page(&mut remote).await.0, "Advanced");
    setup.no_change().await;
}

#[tokio::test]
async fn own_actions_of_the_advanced_setup_are_in_its_menu_only() {
    let actions = vec![
        MenuAction::new("info", "Information"),
        MenuAction::new("debug", "Debug information").advanced(),
    ];
    let setup = setup_with_flow(&[tv("1")], TvSetup::with_actions(actions), |flow| flow).await;
    let mut remote = setup.remote().await;
    start(&mut remote, true).await;
    assert_eq!(
        page(&mut remote).await.1["uc.action"],
        json!(["configure", "add", "remove", "reset", "info"])
    );
    // Sent all the same: not in the list.
    answer(&mut remote, json!({ "uc.action": "debug" })).await;
    assert_eq!(result(&mut remote).await[0], "ERROR");
    start_advanced(&mut remote, true).await;
    assert_eq!(
        page(&mut remote).await.1["uc.action"],
        json!([
            "configure",
            "add",
            "remove",
            "reset",
            "backup",
            "restore",
            "info",
            "debug"
        ])
    );
}

#[tokio::test]
async fn an_aborted_setup_ends_the_search_and_the_pairing_and_stores_nothing() {
    let mut setup = setup_with(&[tv("9")]).await;
    let mut remote = setup.remote().await;

    // During the search.
    start_at(&mut remote, "slow").await;
    abort(&mut remote).await;
    // During the pairing.
    start_at(&mut remote, "10.0.0.3").await;
    assert_eq!(page(&mut remote).await.0, "Pairing");
    answer(&mut remote, json!({ "pin": "slow" })).await;
    abort(&mut remote).await;
    // During the pairing of a reset.
    menu_at(&mut remote, "reset", "10.0.0.3").await;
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
async fn an_abort_on_a_settings_page_stores_nothing() {
    let mut setup = setup_with(&[]).await;
    let mut remote = setup.remote().await;
    start_at(&mut remote, "10.0.0.4").await;
    paired(&mut remote).await;
    connection(&mut remote, "3").await;
    assert_eq!(page(&mut remote).await.0, "Zones");
    abort(&mut remote).await;
    setup.no_change().await;
    assert!(setup.devices.all().is_empty());
}

#[tokio::test]
async fn the_pages_come_in_the_languages_of_the_catalog() {
    let setup = setup_with(&[tv("1")]).await;
    let mut remote = setup.remote().await;

    start_advanced(&mut remote, true).await;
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
    let actions = &menu["settings"][0];
    assert_eq!(actions["label"]["de_DE"], "Aktion");
    let configure = &actions["field"]["dropdown"]["items"][0]["label"];
    assert_eq!(configure["fr_FR"], "Configurer un appareil");
    answer(&mut remote, json!({ "uc.action": "add" })).await;
    assert_eq!(page(&mut remote).await.0, "Advanced setup");
    answer(&mut remote, json!({ "uc.mode": "address" })).await;

    // The text of the driver in its language, the text of the library in the others.
    let address = setup_event(&mut remote).await;
    let note = &address["require_user_action"]["input"]["settings"][0]["field"]["label"]["value"];
    assert_eq!(note["en"], "Enter the IP address of the TV.");
    assert_eq!(note["en_US"], "Enter the IP address of the TV.");
    assert_eq!(
        note["de_DE"],
        "Die IP-Adresse oder den Hostnamen des Geräts eingeben."
    );

    // A message of the flow.
    answer(&mut remote, json!({ "uc.address": "10.0.0.77" })).await;
    let again = setup_event(&mut remote).await;
    assert_eq!(again["error"], "INVALID_INPUT");
    assert_eq!(
        again["error_message"]["de_DE"],
        "Es wurde kein Gerät gefunden."
    );
}

#[tokio::test]
async fn a_configured_device_found_under_another_id_is_not_added_again() {
    // TV 1 knows its id of the new firmware, 11.
    let known = Tv {
        aliases: vec!["11".into()],
        ..tv("1")
    };
    let mut setup = setup_with(std::slice::from_ref(&known)).await;
    let mut remote = setup.remote().await;

    // Found at an address: the address page again names the configured TV.
    menu_at(&mut remote, "add", "updated").await;
    assert_eq!(
        rejected_page(&mut remote).await,
        (
            "Address of the device".to_owned(),
            json!("This device is configured already as TV 1.")
        )
    );
    abort(&mut remote).await;

    // Paired as TV 1: the same.
    menu_at(&mut remote, "add", "10.0.0.3").await;
    assert_eq!(page(&mut remote).await.0, "Pairing");
    answer(&mut remote, json!({ "pin": "as 1" })).await;
    let event = setup_event(&mut remote).await;
    assert_eq!(event["error"], "ALREADY_CONFIGURED", "{event}");
    assert_eq!(
        event["error_message"]["en"], "This device is configured already as TV 1.",
        "{event}"
    );

    setup.no_change().await;
    assert_eq!(setup.devices.all(), [known]);
}

#[tokio::test]
async fn a_settings_page_that_gives_the_id_of_a_configured_device_is_refused() {
    let mut setup = setup_with(&[tv("1")]).await;
    let mut remote = setup.remote().await;
    menu_at(&mut remote, "add", "10.0.0.3").await;
    paired(&mut remote).await;
    // A volume step of 8 makes TV 3 TV 1.
    connection(&mut remote, "8").await;
    assert_eq!(result(&mut remote).await[1], "ALREADY_CONFIGURED");
    setup.no_change().await;
    assert_eq!(setup.devices.all(), [tv("1")]);
}

#[tokio::test]
async fn two_chosen_devices_that_end_with_the_same_id_are_refused() {
    let mut setup =
        setup_with_flow(&[tv("9")], TvSetup::default(), |flow| flow.select_many()).await;
    let mut remote = setup.remote().await;
    start_at(&mut remote, "speakers").await;
    assert_eq!(page(&mut remote).await.0, "Select your device");
    answer(
        &mut remote,
        json!({ "uc.choice.1": "true", "uc.choice.5": "true" }),
    )
    .await;
    paired(&mut remote).await;
    settings_kept(&mut remote).await;
    paired(&mut remote).await;
    // TV 5 becomes TV 1, which this setup has paired already.
    connection(&mut remote, "8").await;
    assert_eq!(result(&mut remote).await[1], "ALREADY_CONFIGURED");
    setup.no_change().await;
    assert_eq!(setup.devices.all(), [tv("9")]);
}

#[tokio::test]
async fn several_devices_are_added_to_the_configured_ones() {
    let mut setup =
        setup_with_flow(&[tv("9")], TvSetup::default(), |flow| flow.select_many()).await;
    let mut remote = setup.remote().await;
    menu_at(&mut remote, "add", "speakers").await;
    assert_eq!(page(&mut remote).await.0, "Select your device");
    answer(
        &mut remote,
        json!({ "uc.choice.1": "true", "uc.choice.5": "true" }),
    )
    .await;
    for _ in 0..2 {
        paired(&mut remote).await;
        settings_kept(&mut remote).await;
    }
    assert_eq!(result(&mut remote).await.to_string(), OK);
    assert_eq!(setup.change().await, DeviceChange::Added(tv("1")));
    assert_eq!(setup.change().await, DeviceChange::Added(tv("5")));
    assert_eq!(setup.devices.all(), [tv("9"), tv("1"), tv("5")]);
}

#[tokio::test]
async fn a_device_found_twice_is_offered_and_paired_once() {
    let mut setup = setup_with(&[]).await;
    let mut remote = setup.remote().await;
    start_at(&mut remote, "twice").await;
    assert_eq!(
        page(&mut remote).await.1,
        json!({ "uc.choice": ["1", "2"] })
    );
    answer(&mut remote, json!({ "uc.choice": "1" })).await;
    paired(&mut remote).await;
    settings_kept(&mut remote).await;
    assert_eq!(result(&mut remote).await.to_string(), OK);
    assert_eq!(setup.change().await, DeviceChange::Added(tv("1")));
    assert_eq!(
        setup.tvs.calls(),
        ["discover twice", "pair 1", "apply connection 1"]
    );
}

#[tokio::test]
async fn the_values_of_the_intro_page_reach_the_driver() {
    let mut setup = setup_with(&[]).await;
    let mut remote = setup.remote().await;
    let intro = json!({ "first": "eu", "uc.expert": "true" });
    start_with(&mut remote, false, intro.clone()).await;
    enter_address(&mut remote, "10.0.0.3").await;
    paired(&mut remote).await;
    settings_kept(&mut remote).await;
    assert_eq!(result(&mut remote).await.to_string(), OK);
    assert_eq!(
        setup.tvs.calls(),
        [
            "discover 10.0.0.3",
            "search first eu",
            "pair 3",
            "pair first eu",
            "apply connection 3"
        ]
    );
    setup.change().await;

    // A value of the pre-search page wins.
    let tvs = TvSetup {
        search_page: true,
        ..TvSetup::default()
    };
    let setup = setup_with_flow(&[], tvs, |flow| flow).await;
    let mut remote = setup.remote().await;
    start_with(&mut remote, false, intro).await;
    assert_eq!(page(&mut remote).await.0, "Advanced setup");
    answer(&mut remote, json!({ "uc.mode": "address" })).await;
    assert_eq!(page(&mut remote).await.0, "Address of the device");
    answer(
        &mut remote,
        json!({ "uc.address": "10.0.0.3", "first": "us" }),
    )
    .await;
    paired(&mut remote).await;
    assert_eq!(
        setup.tvs.calls(),
        [
            "discover 10.0.0.3",
            "search first us",
            "pair 3",
            "pair first us"
        ]
    );
}

#[tokio::test]
async fn a_single_device_stays_one() {
    let actions = vec![MenuAction::new("new", "New TV")];
    let mut setup = setup_with_flow(&[tv("1")], TvSetup::with_actions(actions), |flow| {
        flow.single_device()
    })
    .await;
    let mut remote = setup.remote().await;

    // An action without a device returns one: it replaces the one device.
    start(&mut remote, true).await;
    assert_eq!(page(&mut remote).await.0, "Configuration mode");
    answer(&mut remote, json!({ "uc.action": "new" })).await;
    assert_eq!(result(&mut remote).await.to_string(), OK);
    assert_eq!(setup.change().await, DeviceChange::Removed(tv("1")));
    assert_eq!(setup.change().await, DeviceChange::Added(tv("6")));
    assert_eq!(setup.devices.all(), [tv("6")]);

    // A backup with two devices is refused on the same page.
    open_restore(&mut remote).await;
    let two = serde_json::to_string(&[tv("1"), tv("2")]).unwrap();
    answer(&mut remote, json!({ "uc.config": two })).await;
    let (text, error) = backup_page(&mut remote).await;
    assert_eq!(text, two);
    assert_eq!(
        error,
        "This driver has one device: the backup has more than one."
    );
    setup.no_change().await;
}

#[tokio::test]
async fn a_single_device_without_a_device_offers_reset_and_restore() {
    let mut setup = setup_with_flow(&[], TvSetup::with_actions(Vec::new()), |flow| {
        flow.single_device()
    })
    .await;
    let mut remote = setup.remote().await;
    start(&mut remote, true).await;
    assert_eq!(page(&mut remote).await.1, json!({ "uc.action": ["reset"] }));
    abort(&mut remote).await;
    // Nothing to back up.
    start_advanced(&mut remote, true).await;
    assert_eq!(
        page(&mut remote).await.1,
        json!({ "uc.action": ["reset", "restore"] })
    );
    // `add` and `remove` sent all the same are refused.
    for action in ["add", "remove"] {
        if action == "remove" {
            start(&mut remote, true).await;
            page(&mut remote).await;
        }
        answer(&mut remote, json!({ "uc.action": action })).await;
        assert_eq!(result(&mut remote).await[1], "INVALID_INPUT", "{action}");
    }
    setup.no_change().await;
}

#[tokio::test]
async fn own_actions_add_or_refuse_a_device() {
    let actions = vec![
        MenuAction::new("new", "New TV"),
        MenuAction::for_device("steal", "Take the id of TV 1"),
        MenuAction::new("again", "Ask again"),
    ];
    let mut setup = setup_with_flow(
        &[tv("1"), tv("2")],
        TvSetup::with_actions(actions),
        |flow| flow,
    )
    .await;
    let mut remote = setup.remote().await;
    let run = async |remote: &mut RemoteSimulator, action: &str| {
        start(remote, true).await;
        assert_eq!(page(remote).await.0, "Configuration mode");
        answer(remote, json!({ "uc.action": action })).await;
        if action == "steal" {
            device(remote, "Take the id of TV 1", json!(["1", "2"]), "2").await;
        }
        result(remote).await
    };

    // An action for a device that returns the id of another configured device.
    assert_eq!(run(&mut remote, "steal").await[1], "ALREADY_CONFIGURED");
    setup.no_change().await;
    // Asking again without a form before it is a mistake of the driver.
    assert_eq!(run(&mut remote, "again").await[1], "OTHER");
    setup.no_change().await;
    // An action without a device adds the device it returns.
    assert_eq!(run(&mut remote, "new").await.to_string(), OK);
    assert_eq!(setup.change().await, DeviceChange::Added(tv("6")));
    assert_eq!(setup.devices.all(), [tv("1"), tv("2"), tv("6")]);
}

#[tokio::test]
async fn an_own_action_with_an_id_of_the_library_is_left_out() {
    let actions = vec![
        MenuAction::new("reset", "Not the library's"),
        MenuAction::new("info", "Information"),
    ];
    let setup = setup_with_flow(&[tv("1")], TvSetup::with_actions(actions), |flow| flow).await;
    let mut remote = setup.remote().await;
    start(&mut remote, true).await;
    assert_eq!(
        page(&mut remote).await.1["uc.action"],
        json!(["configure", "add", "remove", "reset", "info"])
    );
}

#[tokio::test]
async fn an_abort_during_the_settings_or_an_action_stores_nothing() {
    let actions = vec![MenuAction::for_device("slow", "Slow")];
    let mut setup = setup_with_flow(&[tv("1")], TvSetup::with_actions(actions), |flow| flow).await;
    let mut remote = setup.remote().await;

    // While the driver applies a settings page.
    start_at(&mut remote, "10.0.0.3").await;
    paired(&mut remote).await;
    connection(&mut remote, "9").await;
    abort(&mut remote).await;
    // While an action runs.
    start(&mut remote, true).await;
    assert_eq!(page(&mut remote).await.0, "Configuration mode");
    // The one device needs no device page.
    answer(&mut remote, json!({ "uc.action": "slow" })).await;
    abort(&mut remote).await;

    tokio::time::sleep(Duration::from_millis(100)).await;
    setup.tvs.release.notify_waiters();
    setup.no_change().await;
    assert_eq!(
        setup.tvs.calls(),
        [
            "discover 10.0.0.3",
            "pair 3",
            "apply connection 3",
            "slow 1"
        ]
    );
    assert_eq!(setup.devices.all(), [tv("1")]);
}

/// Collects what is logged at debug level and above on this thread, where the test and the
/// driver's tasks run.
#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<u8>>>);

impl io::Write for Log {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl<'a> MakeWriter<'a> for Log {
    type Writer = Self;

    fn make_writer(&'a self) -> Self::Writer {
        self.clone()
    }
}

#[tokio::test]
async fn the_steps_of_a_first_setup_are_logged() {
    let log = Log::default();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::DEBUG)
        .with_ansi(false)
        .with_writer(log.clone())
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);
    // With one dispatcher, tracing asks the thread that meets a log call first whether it
    // is wanted, and remembers the answer: the thread of another test says no. With two, it
    // asks both.
    let _second = tracing::Dispatch::new(tracing::subscriber::NoSubscriber::default());

    let mut setup = setup_with(&[]).await;
    let mut remote = setup.remote().await;
    start(&mut remote, false).await;
    assert_eq!(page(&mut remote).await.0, "Select your device");
    answer(&mut remote, json!({ "uc.choice": "1" })).await;
    paired(&mut remote).await;
    settings_kept(&mut remote).await;
    assert_eq!(result(&mut remote).await.to_string(), OK);
    setup.change().await;

    let text = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
    let steps: Vec<&str> = text
        .lines()
        .filter(|line| line.contains("enters a setup step"))
        .filter_map(|line| line.split("step=").nth(1)?.split_whitespace().next())
        .map(|step| step.trim_matches('"'))
        .collect();
    assert_eq!(
        steps,
        [
            "advanced", "search", "discover", "choice", "pair", "settings", "store", "done"
        ]
    );
    // With the page of the step and the setup it belongs to.
    let settings = text
        .lines()
        .find(|line| line.contains(r#"step="settings""#))
        .unwrap();
    assert!(settings.contains("settings.connection"), "{settings}");
    assert!(settings.contains("setup="), "{settings}");
}

#[cfg(feature = "testing")]
#[tokio::test]
async fn the_driver_s_part_runs_with_a_setup_script() {
    use ucr_integration::setup::SetupScript;

    let tvs = expert_tvs();
    // `discover` with the search the user entered.
    let script = SetupScript::new().expert();
    let search = script.address_search("10.0.0.3", Default::default());
    let found = tvs.discover(&search).await.unwrap();
    assert_eq!(found.len(), 1);

    // `pair`: a wrong PIN, then the right one.
    let script = SetupScript::new()
        .expert()
        .answer("Pairing", [("pin", "0000")])
        .answer("Pairing", [("pin", "1234")]);
    let mut ui = script.ui();
    assert_eq!(tvs.pair(&mut ui, tv("3")).await.unwrap(), tv("3"));
    let shown = script.shown();
    assert_eq!(shown.len(), 2);
    assert_eq!(shown[1].error(), Some("Wrong PIN"));
    assert!(script.is_done());

    // `action`: a confirmation.
    let script = SetupScript::new().confirm("Information");
    let changed = tvs.action(&mut script.ui(), "info", None).await.unwrap();
    assert_eq!(changed, None);
    assert_eq!(
        tvs.calls(),
        [
            "discover 10.0.0.3",
            "search expert",
            "pair 3",
            "pair expert",
            "info none"
        ]
    );
}

#[tokio::test]
async fn bind_warns_about_a_missing_intro_page_or_field() {
    let log = Log::default();
    let subscriber = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_writer(log.clone())
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);
    let _second = tracing::Dispatch::new(tracing::subscriber::NoSubscriber::default());
    let dir = std::env::temp_dir().join(format!("ucr-integration-bind-{}", std::process::id()));
    let devices = DeviceStore::<Tv>::with(ConfigStore::at(dir.join("devices.json")))
        .await
        .unwrap();
    let flow = || DeviceSetupFlow::new(TvSetup::default(), devices.clone());

    // An intro page without the checkbox of the advanced setup.
    let intro = Form::new("Test driver").field(Field::label(
        "info",
        "Test driver",
        "A driver for the tests.",
    ));
    let metadata = common::metadata_without_intro().with_setup_form(intro);
    let driver = Driver::start_from(metadata, |builder| builder.setup(flow())).await;
    driver.shutdown().await.unwrap();
    // No intro page at all.
    let driver = Driver::start_from(common::metadata_without_intro(), |b| b.setup(flow())).await;
    driver.shutdown().await.unwrap();

    let text = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
    let warnings: Vec<&str> = text.lines().filter(|line| line.contains("WARN")).collect();
    assert_eq!(warnings.len(), 2, "{text}");
    assert!(
        warnings[0].contains("field=\"uc.expert\""),
        "{}",
        warnings[0]
    );
    assert!(warnings[1].contains("is not used"), "{}", warnings[1]);
}
