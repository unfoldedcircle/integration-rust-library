//! A driver with several devices: the standard setup flow finds, pairs and stores them, and
//! the running driver follows the stored list. The devices are imaginary lamps: two are
//! "found in the network", any other is reached by entering an address.
//!
//! Run it with `cargo run --example devices`, register it in the Remote as an external
//! integration with the URL `ws://<address of this computer>:9094` and start its setup.
//! Start the setup again to add, remove or reset lamps. The list is kept in `lamps.json`.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use tracing::{info, warn};
use ucr_integration::config::{DeviceChange, DeviceConfig, DeviceStore};
use ucr_integration::entity::{
    CommandError, Entity, EntityHandle, Switch, SwitchCommand, SwitchState,
};
use ucr_integration::i18n::{Args, Catalog};
use ucr_integration::setup::{
    Candidate, Confirmation, DeviceSetup, DeviceSetupFlow, Field, Form, SetupContext, SetupError,
};
use ucr_integration::supervisor::{ConnectError, Link, Supervisor};
use ucr_integration::{DeviceHandle, DriverMetadata, Error, Integration, IntegrationHandle};

/// A lamp as the driver stores it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Lamp {
    id: String,
    name: String,
    address: String,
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
    }
}

/// How a lamp is found and paired. Everything else of the setup is the standard flow, whose
/// pages the library has in its own languages.
struct LampSetup {
    /// The texts of the pairing page, from `examples/locales/devices`.
    texts: Catalog,
}

impl DeviceSetup for LampSetup {
    type Device = Lamp;
    type Found = Lamp;

    async fn discover(
        &self,
        _ctx: &SetupContext,
        address: Option<&str>,
    ) -> Result<Vec<Candidate<Lamp>>, SetupError> {
        // A real driver searches with `_ctx.discovery()`, or asks the device at the address.
        let found = match address {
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

    async fn pair(&self, ctx: &mut SetupContext, found: Lamp) -> Result<Lamp, SetupError> {
        let name = Args::new().with("name", found.name.as_str());
        let page = Confirmation::new(self.texts.text("pairing.title"))
            .message(self.texts.format("pairing.message", &name));
        ctx.confirm(page).await?;
        Ok(found)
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
                    // Only the name changed: the connection stays, the entity gets the name.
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
    // The first page of the setup only says what the example does: the Remote keeps it until
    // the version of the driver changes.
    let intro = Field::label("info", texts.text("intro.label"), texts.text("intro.text"));
    let metadata = DriverMetadata::new(
        "devices-example",
        "Devices example",
        env!("CARGO_PKG_VERSION"),
    )?
    // Its own port, so that several examples can run and be configured at once.
    .with_port(9094)
    .with_setup_form(Form::new(texts.text("intro.title")).field(intro));
    let integration = Integration::builder(metadata)
        // The menu of a later setup also offers the log level, as an expert setting.
        .setup(DeviceSetupFlow::new(LampSetup { texts }, lamps.clone()).with_log_level(log))
        .bind()
        .await?;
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
