//! A standard setup flow for hubs that are linked with a button, as many smart home hubs are.
//! The hubs are imaginary: two are "found in the network", any other is reached by its IP
//! address in the advanced setup. The imaginary user presses the link button too late the first
//! time.
//!
//! What it shows:
//! - `select_many`: the user ticks several hubs, which are linked and configured one after
//!   the other and stored together;
//! - `SetupUi::wait_for`: a page that moves on by itself when the button is pressed, with an
//!   image, shown again with `Confirmation::error` when the hub saw no press;
//! - a settings page with a number, a dropdown and a checkbox;
//! - own menu actions: `MenuAction::for_device` links a hub again, chosen on the device page,
//!   and changes it; `MenuAction::new` needs no hub, shows no device page and changes nothing;
//! - `with_log_level`: the log level as the last action of the menu of an advanced later
//!   setup, with debug and trace for the example only (`LogHandle::with_driver_targets`). That
//!   menu also offers the backup and the restore of the library.
//!
//! Run it with `cargo run --example setup_hub`, register it in the Remote as an external
//! integration with the URL `ws://<address of this computer>:9103` and start its setup. The
//! hubs are kept in `hubs.json`. The cookbook walks through this example in the chapter "The
//! examples":
//! <https://unfoldedcircle.github.io/integration-rust-sdk/setup/examples.html>

use std::net::IpAddr;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tracing::info;
use ucr_integration::config::{DeviceChange, DeviceConfig, DeviceStore};
use ucr_integration::i18n::{Args, Catalog};
use ucr_integration::setup::{
    Candidate, Confirmation, DeviceSetup, DeviceSetupFlow, Field, Form, InputValues, MenuAction,
    Search, SettingsContext, SetupError, SetupUi,
};
use ucr_integration::{DriverMetadata, Integration};

/// A picture of the link button: a PNG, base64 encoded.
const LINK_BUTTON: &str = "iVBORw0KGgoAAAANSUhEUgAAABgAAAAYCAIAAABvFaqvAAAAdElEQVR42uXUMQ7AIAwDQD+nr2PuYzvnG2VDbSAmIG9YnSr1ZBUSvKJg+PamyULtA+tCLCSJKQenWDrO+kG2mAG0WqcvBa5c5WkPt0LoSxDOQ7wL78WgSIlKnQjt/2zZ8WsupGxElEOrXCOyxaZcteLlv5cKxWtnbEb2ON8AAAAASUVORK5CYII=";
/// How often the user is asked to press the button before the setup gives up.
const TRIES: u32 = 3;

/// A hub as the driver stores it.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Hub {
    id: String,
    name: String,
    address: IpAddr,
    /// The key the hub gave when it was linked.
    key: String,
    poll_seconds: u32,
    /// `all`, `favorites` or `none`.
    scenes: String,
    groups: bool,
}

impl DeviceConfig for Hub {
    fn id(&self) -> &str {
        &self.id
    }

    fn name(&self) -> &str {
        &self.name
    }
}

/// A hub as the search found it, before it is linked.
struct Found {
    id: String,
    name: String,
    address: IpAddr,
}

/// Asks the hub for a key until the link button is pressed or the hub gives up, and returns
/// the key, or `None` if the button was not pressed. The imaginary user presses it at the
/// second try.
async fn request_key(hub: &Found, attempt: u32) -> Option<String> {
    tokio::time::sleep(Duration::from_secs(4)).await;
    (attempt > 1).then(|| format!("key-of-{}", hub.id))
}

/// How a hub is found, linked and configured.
struct HubSetup {
    /// The texts of the example, from `examples/locales/setup_hub`.
    texts: Catalog,
}

impl HubSetup {
    /// The conversation of linking a hub: returns its key.
    async fn link(&self, ui: &mut SetupUi, hub: &Found) -> Result<String, SetupError> {
        let name = Args::new().with("name", hub.name.as_str());
        let mut page = Confirmation::new(self.texts.text("link.title"))
            .id("link")
            .message(self.texts.format("link.message", &name))
            .image(LINK_BUTTON);
        for attempt in 1..=TRIES {
            // The page is shown while the driver asks the hub for a key.
            match ui.wait_for(page.clone(), request_key(hub, attempt)).await? {
                Some(key) => return Ok(key),
                None => page = page.error(self.texts.text("link.not_pressed")),
            }
        }
        Err(SetupError::timeout(self.texts.text("link.timeout")))
    }
}

impl DeviceSetup for HubSetup {
    type Device = Hub;
    type Found = Found;

    async fn discover(&self, search: &Search) -> Result<Vec<Candidate<Found>>, SetupError> {
        // A hub as it answers: its id, its name and its address.
        let hub = |id: &str, name: &str, address: IpAddr| Found {
            id: id.to_owned(),
            name: name.to_owned(),
            address,
        };
        let found = match search.address() {
            Some(address) => {
                let address: IpAddr = address.parse().map_err(|_| {
                    SetupError::invalid_input(self.texts.text("error.not_an_address"))
                })?;
                vec![hub(&format!("hub-{address}"), "Hub", address)]
            }
            // A real driver searches the network with `search.discovery()`, see the module
            // `ucr_integration::discovery`. The imaginary network has two hubs.
            None => vec![
                hub("hub-a", "Ground floor", [192, 168, 1, 41].into()),
                hub("hub-b", "First floor", [192, 168, 1, 42].into()),
            ],
        };
        let candidate = |hub: Found| {
            let label = format!("{} ({})", hub.name, hub.address);
            Candidate::new(hub.id.clone(), label, hub)
        };
        Ok(found.into_iter().map(candidate).collect())
    }

    async fn pair(&self, ui: &mut SetupUi, hub: Found) -> Result<Hub, SetupError> {
        let key = self.link(ui, &hub).await?;
        Ok(Hub {
            id: hub.id,
            name: hub.name,
            address: hub.address,
            key,
            poll_seconds: 5,
            scenes: "all".to_owned(),
            groups: true,
        })
    }

    fn settings_form(&self, _page: &str, hub: &Hub, _ctx: &SettingsContext) -> Option<Form> {
        let texts = &self.texts;
        let poll = Field::number("poll", texts.text("settings.poll"), hub.poll_seconds)
            .min(1)
            .max(60)
            .unit(texts.text("settings.seconds"));
        let scenes = [
            ("all", texts.text("settings.scenes_all")),
            ("favorites", texts.text("settings.scenes_favorites")),
            ("none", texts.text("settings.scenes_none")),
        ];
        let scenes =
            Field::dropdown("scenes", texts.text("settings.scenes"), scenes).selected(&hub.scenes);
        let groups = Field::checkbox("groups", texts.text("settings.groups"), hub.groups);
        let name = Args::new().with("name", hub.name.as_str());
        let title = texts.format("settings.title", &name);
        Some(Form::new(title).field(poll).field(scenes).field(groups))
    }

    async fn apply_settings(
        &self,
        _page: &str,
        hub: Hub,
        input: &InputValues,
    ) -> Result<Hub, SetupError> {
        Ok(Hub {
            poll_seconds: input.parse("poll")?,
            scenes: input.text("scenes")?.to_owned(),
            groups: input.checked("groups"),
            ..hub
        })
    }

    fn menu_actions(&self) -> Vec<MenuAction> {
        vec![
            MenuAction::for_device("link_again", self.texts.text("menu.link_again")),
            MenuAction::new("search_lights", self.texts.text("menu.search_lights")),
        ]
    }

    async fn action(
        &self,
        ui: &mut SetupUi,
        action: &str,
        hub: Option<Hub>,
    ) -> Result<Option<Hub>, SetupError> {
        match (action, hub) {
            ("link_again", Some(hub)) => {
                let found = Found {
                    id: hub.id.clone(),
                    name: hub.name.clone(),
                    address: hub.address,
                };
                let key = self.link(ui, &found).await?;
                // The library stores the hub in place of the chosen one.
                Ok(Some(Hub { key, ..hub }))
            }
            ("search_lights", None) => {
                let page = Confirmation::new(self.texts.text("lights.title"))
                    .id("search_lights")
                    .message(self.texts.text("lights.message"));
                ui.wait_for(page, tokio::time::sleep(Duration::from_secs(3)))
                    .await?;
                // Nothing to store: the running driver adds the new lights.
                Ok(None)
            }
            _ => Err(SetupError::not_supported()),
        }
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // The page of the log level also offers debug for this example only, with the lines of the
    // library: the messages with the Remote and the setup belong in most bug reports.
    let log = ucr_integration::logging::init()
        .with_driver_targets([env!("CARGO_CRATE_NAME"), "ucr_integration"]);

    let texts = Catalog::builder()
        .language("en_US", include_str!("locales/setup_hub/en_US.json"))
        .language("de_DE", include_str!("locales/setup_hub/de_DE.json"))
        .build()?;
    // The intro page says what the example does: the Remote keeps it until the version of
    // the driver changes.
    let intro = Field::label("info", texts.text("intro.label"), texts.text("intro.text"));
    let metadata = DriverMetadata::new(
        "setup-hub-example",
        "Setup hub example",
        env!("CARGO_PKG_VERSION"),
    )?
    // Its own port, so that several examples can run and be configured at once.
    .with_port(9103);
    let intro = Form::new(texts.text("intro.title")).field(intro);

    let hubs = DeviceStore::<Hub>::open("hubs.json").await?;
    let flow = DeviceSetupFlow::new(HubSetup { texts }, hubs.clone())
        .select_many()
        // The menu of an advanced later setup also offers the log level, as its last action.
        .with_log_level(log);
    // The intro page: what the example does, and the checkbox of the advanced setup.
    let metadata = metadata.with_setup_form(intro.field(flow.advanced_field()));
    let integration = Integration::builder(metadata).setup(flow).bind().await?;
    info!("listening on {}", integration.local_addr());

    // What the setup stored. `examples/devices.rs` shows a driver that adds its devices and
    // entities from it.
    tokio::spawn(async move {
        let mut changes = hubs.changes();
        while let Some(change) = changes.next().await {
            match change {
                DeviceChange::Added(hub) => info!("hub added: {}", hub.name),
                DeviceChange::Updated { new, .. } => info!("hub changed: {}", new.name),
                DeviceChange::Removed(hub) => info!("hub removed: {}", hub.name),
                _ => {}
            }
        }
    });

    // Until Ctrl-C or SIGTERM.
    integration.run_until_shutdown().await?;
    Ok(())
}
