//! A driver with several devices: the standard setup flow finds, pairs, configures and stores
//! them, and the running driver follows the stored list. The devices are imaginary lamps: two
//! are "found in the network", any other is reached by its address in the advanced setup.
//!
//! The driver's part of the setup: pairing waits on a page until the button of the lamp is
//! "pressed" (after 3 seconds), two settings pages follow, and the menu of a later setup has
//! an own action that lets a lamp blink, chosen on the device page. With the advanced setup
//! ticked on the intro page, a third settings page asks for the polling interval, and the menu
//! also offers the backup, the restore and the log level.
//!
//! Run it with `cargo run --example devices`, register it in the Remote as an external
//! integration with the URL `ws://<address of this computer>:9094` and start its setup.
//! Start the setup again to add, configure, remove or reset lamps. The list is kept in
//! `lamps.json`.

use std::collections::HashMap;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tracing::{info, warn};
use ucr_integration::config::{DeviceChange, DeviceConfig, DeviceStore};
use ucr_integration::entity::{
    CommandError, Entity, EntityHandle, Switch, SwitchCommand, SwitchState,
};
use ucr_integration::i18n::{Args, Catalog};
use ucr_integration::setup::{
    Candidate, Confirmation, DeviceSetup, DeviceSetupFlow, Field, Form, InputValues, MenuAction,
    Search, SettingsContext, SetupError, SetupUi,
};
use ucr_integration::supervisor::{ConnectError, Link, Supervisor};
use ucr_integration::{DeviceHandle, DriverMetadata, Error, Integration, IntegrationHandle};

/// A lamp as the driver stores it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Lamp {
    id: String,
    name: String,
    address: String,
    /// How long the lamp takes to switch, in milliseconds. A file of an older version of the
    /// example has none.
    #[serde(default)]
    fade_ms: u32,
    /// How often the driver asks the lamp for its state, in seconds: a setting of the advanced setup.
    #[serde(default = "default_poll_s")]
    poll_s: u32,
}

fn default_poll_s() -> u32 {
    30
}

impl DeviceConfig for Lamp {
    fn id(&self) -> &str {
        &self.id
    }

    fn name(&self) -> &str {
        &self.name
    }
}

fn lamp(name: &str, address: &str) -> Lamp {
    Lamp {
        id: format!("lamp-{}", address.replace('.', "-")),
        name: name.to_owned(),
        address: address.to_owned(),
        fade_ms: 500,
        poll_s: default_poll_s(),
    }
}

/// Waits until the button of the lamp is pressed. The imaginary user presses it after 3 s.
async fn button_pressed(_lamp: &Lamp) {
    tokio::time::sleep(Duration::from_secs(3)).await;
}

/// How a lamp is found, paired and configured. Everything else of the setup is the standard
/// flow, whose pages the library has in its own languages.
struct LampSetup {
    /// The texts of the driver's pages, from `examples/locales/devices`.
    texts: Catalog,
}

impl DeviceSetup for LampSetup {
    type Device = Lamp;
    type Found = Lamp;
    const SETTINGS_PAGES: &'static [&'static str] = &["name", "fade", "polling"];

    async fn discover(&self, search: &Search) -> Result<Vec<Candidate<Lamp>>, SetupError> {
        // A real driver searches with `search.discovery()`, or asks the device at the address.
        let found = match search.address() {
            Some(address) => vec![lamp("Lamp", address)],
            None => vec![
                lamp("Desk lamp", "192.168.1.21"),
                lamp("Floor lamp", "192.168.1.22"),
            ],
        };
        let candidate = |lamp: Lamp| {
            let label = format!("{} ({})", lamp.name, lamp.address);
            Candidate::new(lamp.id.clone(), label, lamp)
        };
        Ok(found.into_iter().map(candidate).collect())
    }

    async fn pair(&self, ui: &mut SetupUi, found: Lamp) -> Result<Lamp, SetupError> {
        // The page moves on by itself once the button is pressed.
        let name = Args::new().with("name", found.name.as_str());
        let page = Confirmation::new(self.texts.text("pairing.title"))
            .id("pairing")
            .message(self.texts.format("pairing.message", &name));
        ui.wait_for(page, button_pressed(&found)).await?;
        Ok(found)
    }

    fn settings_form(&self, page: &str, lamp: &Lamp, ctx: &SettingsContext) -> Option<Form> {
        let texts = &self.texts;
        match page {
            "name" => {
                let name = Field::text("name", texts.text("settings.name")).value(&lamp.name);
                Some(Form::new(texts.text("settings.title")).field(name))
            }
            "fade" => {
                let fade = Field::number("fade_ms", texts.text("settings.fade"), lamp.fade_ms)
                    .min(0)
                    .max(5000)
                    .unit("ms");
                Some(Form::new(texts.text("settings.title")).field(fade))
            }
            // Only in the advanced setup, ticked on the intro page.
            "polling" if ctx.expert() => {
                let poll = Field::number("poll_s", texts.text("settings.poll"), lamp.poll_s)
                    .min(5)
                    .max(300)
                    .unit("s");
                Some(Form::new(texts.text("settings.title")).field(poll))
            }
            _ => None,
        }
    }

    async fn apply_settings(
        &self,
        page: &str,
        mut lamp: Lamp,
        input: &InputValues,
    ) -> Result<Lamp, SetupError> {
        match page {
            "name" => {
                let name = input.text("name")?.trim();
                if name.is_empty() {
                    // The same page again, with the message.
                    return Err(SetupError::invalid_input(
                        self.texts.text("settings.no_name"),
                    ));
                }
                lamp.name = name.to_owned();
            }
            "fade" => lamp.fade_ms = input.parse("fade_ms")?,
            _ => lamp.poll_s = input.parse("poll_s")?,
        }
        Ok(lamp)
    }

    fn menu_actions(&self) -> Vec<MenuAction> {
        vec![MenuAction::for_device(
            "blink",
            self.texts.text("blink.action"),
        )]
    }

    async fn action(
        &self,
        ui: &mut SetupUi,
        action: &str,
        lamp: Option<Lamp>,
    ) -> Result<Option<Lamp>, SetupError> {
        let (Some(lamp), "blink") = (lamp, action) else {
            return Err(SetupError::not_supported());
        };
        let name = Args::new().with("name", lamp.name.as_str());
        let page = Confirmation::new(self.texts.text("blink.title"))
            .id("blink")
            .message(self.texts.format("blink.message", &name));
        ui.confirm(page).await?;
        // Nothing to store.
        Ok(None)
    }
}

/// Switches a lamp. The imaginary lamp does what it is told.
async fn switch(lamp: EntityHandle<Switch>, command: SwitchCommand) -> Result<(), CommandError> {
    let state = match command {
        SwitchCommand::On => SwitchState::On,
        SwitchCommand::Off => SwitchState::Off,
        _ => return Err(CommandError::NotImplemented("only on and off".into())),
    };
    lamp.update(state).await.ok();
    Ok(())
}

/// One connection to a lamp: it stays until no Remote uses the lamp anymore.
async fn connection(link: Link, lamp: Lamp) -> Result<(), ConnectError> {
    info!(address = lamp.address, "connected to {}", lamp.name);
    link.connected().await;
    link.released().await;
    info!("disconnected from {}", lamp.name);
    Ok(())
}

/// A lamp in the running driver.
struct Running {
    device: DeviceHandle,
    switch: EntityHandle<Switch>,
}

/// The entity of a lamp.
fn entity(lamp: &Lamp) -> Entity<Switch> {
    Switch::entity(format!("switch.{}", lamp.id), lamp.name.clone())
}

/// Adds a configured lamp to the running driver: a device with one entity, kept connected
/// while a Remote uses it.
async fn add(handle: &IntegrationHandle, lamp: Lamp) -> Result<Running, Error> {
    let device = handle.add_device(lamp.id.clone()).await?;
    let handler = switch as fn(EntityHandle<Switch>, SwitchCommand) -> _;
    let switch = device
        .add_entity(entity(&lamp).with_attributes(SwitchState::Off), handler)
        .await?;
    Supervisor::new(&device).run(move |link| connection(link, lamp.clone()));
    Ok(Running { device, switch })
}

/// Keeps the devices of the running driver the same as the stored lamps.
async fn follow(handle: IntegrationHandle, lamps: DeviceStore<Lamp>) -> Result<(), Error> {
    let mut devices: HashMap<String, Running> = HashMap::new();
    let mut changes = lamps.changes();
    // First the lamps that are stored, then what a setup changes.
    while let Some(change) = changes.next().await {
        match change {
            DeviceChange::Added(lamp) => {
                info!("adding {}", lamp.name);
                devices.insert(lamp.id.clone(), add(&handle, lamp).await?);
            }
            DeviceChange::Updated { old, new: lamp } => {
                if old.address == lamp.address {
                    // The name or the fade time changed: the connection stays, the entity gets
                    // the name.
                    if let Some(running) = devices.get(&lamp.id) {
                        running.switch.redefine(entity(&lamp)).await?;
                    }
                    continue;
                }
                // A new address: start over with it. The connection function of the
                // supervisor holds the old one.
                if let Some(running) = devices.remove(&lamp.id) {
                    running.device.remove().await?;
                }
                devices.insert(lamp.id.clone(), add(&handle, lamp).await?);
            }
            DeviceChange::Removed(lamp) => {
                info!("removing {}", lamp.name);
                if let Some(running) = devices.remove(&lamp.id) {
                    running.device.remove().await?;
                }
            }
            _ => {}
        }
    }
    Ok(())
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // The level is info, or what the environment variable `UC_LOG_LEVEL` says.
    let log = ucr_integration::logging::init();

    let lamps = DeviceStore::<Lamp>::open("lamps.json").await?;
    // One document per language, here as part of the binary. `Catalog::from_dir` reads
    // them from a directory instead, where a new language is a new file.
    let texts = Catalog::builder()
        .language("en_US", include_str!("locales/devices/en_US.json"))
        .language("de_DE", include_str!("locales/devices/de_DE.json"))
        .build()?;
    // The intro page says what the example does: the Remote keeps it until the version of
    // the driver changes.
    let intro = Field::label("info", texts.text("intro.label"), texts.text("intro.text"));
    let metadata = DriverMetadata::new(
        "devices-example",
        "Devices example",
        env!("CARGO_PKG_VERSION"),
    )?
    // Its own port, so that several examples can run and be configured at once.
    .with_port(9094);
    let intro = Form::new(texts.text("intro.title")).field(intro);
    let flow = DeviceSetupFlow::new(LampSetup { texts }, lamps.clone())
        // The menu of an advanced later setup also offers the log level, as its last action.
        .with_log_level(log);
    // The intro page: what the example does, and the checkbox of the advanced setup.
    let metadata = metadata.with_setup_form(intro.field(flow.advanced_field()));
    let integration = Integration::builder(metadata).setup(flow).bind().await?;
    info!("listening on {}", integration.local_addr());

    let handle = integration.handle();
    tokio::spawn(async move {
        if let Err(error) = follow(handle, lamps).await {
            warn!(%error, "not following the configured lamps anymore");
        }
    });

    // Until Ctrl-C or SIGTERM.
    integration.run_until_shutdown().await?;
    Ok(())
}
