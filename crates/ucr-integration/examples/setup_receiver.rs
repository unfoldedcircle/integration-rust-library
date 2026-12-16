//! A standard setup flow with several settings pages, as for an AV receiver: the receiver needs
//! no pairing, and its settings are declared pages that the library shows, checks and shows
//! again. The receivers are imaginary: two are "found in the network", any other is reached by
//! its IP address in the advanced setup.
//!
//! What it shows:
//! - `SETTINGS_PAGES` with two pages, `connection` and `zones`; `settings_form` skips the
//!   page `zones` for a receiver with one zone, and adds the address to `connection` only
//!   when the receiver is configured from the menu (`SettingsContext::is_new`);
//! - `apply_settings` that rejects values: an error of invalid input shows the same page
//!   again with the message, also an error of `InputValues::parse`;
//! - `configure` in the menu of a later setup, which the library offers and selects because
//!   there are settings pages; with several receivers the device page asks which one;
//! - the getters of `InputValues`: `get`, `parse` and `iter`;
//! - unit tests of `settings_form` and `apply_settings` as plain functions, with values
//!   collected into `InputValues`. Run them with `cargo test --example setup_receiver`.
//!
//! Run it with `cargo run --example setup_receiver`, register it in the Remote as an external
//! integration with the URL `ws://<address of this computer>:9104` and start its setup. The
//! receivers are kept in `receivers.json`. The cookbook walks through this example in the
//! chapter "The examples":
//! <https://unfoldedcircle.github.io/integration-rust-sdk/setup/examples.html>

use std::net::IpAddr;

use serde::{Deserialize, Serialize};
use tracing::info;
use ucr_integration::config::{DeviceChange, DeviceConfig, DeviceStore};
use ucr_integration::i18n::{Args, Catalog, CatalogError};
use ucr_integration::setup::{
    Candidate, DeviceSetup, DeviceSetupFlow, Field, Form, InputValues, Search, SettingsContext,
    SetupError, SetupUi,
};
use ucr_integration::{DriverMetadata, Integration};

/// A receiver as the driver stores it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Receiver {
    id: String,
    name: String,
    address: IpAddr,
    /// In dB.
    volume_step: f64,
    startup_volume: u8,
    max_volume: u8,
    /// The names of the zones, the main zone first.
    zones: Vec<String>,
}

impl DeviceConfig for Receiver {
    fn id(&self) -> &str {
        &self.id
    }

    fn name(&self) -> &str {
        &self.name
    }
}

/// A receiver as it answers in the network: its serial number, model, address and the names
/// of its zones.
fn receiver(serial: &str, model: &str, address: IpAddr, zones: &[&str]) -> Receiver {
    Receiver {
        id: serial.to_owned(),
        name: model.to_owned(),
        address,
        volume_step: 1.0,
        startup_volume: 30,
        max_volume: 80,
        zones: zones.iter().map(|zone| (*zone).to_owned()).collect(),
    }
}

/// The texts of the example, from `examples/locales/setup_receiver`.
fn texts() -> Result<Catalog, CatalogError> {
    Catalog::builder()
        .language("en_US", include_str!("locales/setup_receiver/en_US.json"))
        .language("de_DE", include_str!("locales/setup_receiver/de_DE.json"))
        .build()
}

/// How a receiver is found and configured.
struct ReceiverSetup {
    texts: Catalog,
}

impl DeviceSetup for ReceiverSetup {
    type Device = Receiver;
    type Found = Receiver;
    const SETTINGS_PAGES: &'static [&'static str] = &["connection", "zones"];

    async fn discover(&self, search: &Search) -> Result<Vec<Candidate<Receiver>>, SetupError> {
        let found = match search.address() {
            Some(address) => {
                let address: IpAddr = address.parse().map_err(|_| {
                    SetupError::invalid_input(self.texts.text("error.not_an_address"))
                })?;
                let serial = format!("avr-{address}");
                vec![receiver(&serial, "AVR 2000", address, &["Main", "Zone 2"])]
            }
            // A real driver searches the network with `search.discovery()`, see the module
            // `ucr_integration::discovery`. The imaginary network has two receivers.
            None => vec![
                receiver(
                    "avr-living",
                    "AVR 4000",
                    [192, 168, 1, 51].into(),
                    &["Main", "Kitchen", "Terrace"],
                ),
                receiver(
                    "avr-office",
                    "AVR 1000",
                    [192, 168, 1, 52].into(),
                    &["Main"],
                ),
            ],
        };
        let candidate = |r: Receiver| {
            let label = format!("{} ({})", r.name, r.address);
            Candidate::new(r.id.clone(), label, r)
        };
        Ok(found.into_iter().map(candidate).collect())
    }

    async fn pair(&self, _ui: &mut SetupUi, receiver: Receiver) -> Result<Receiver, SetupError> {
        // No pairing: the receiver is set up at once, and the settings pages follow.
        Ok(receiver)
    }

    fn settings_form(
        &self,
        page: &str,
        receiver: &Receiver,
        ctx: &SettingsContext,
    ) -> Option<Form> {
        let texts = &self.texts;
        match page {
            "connection" => {
                let mut form = Form::new(texts.text("connection.title"));
                // A new receiver was just found at its address; a configured one may have
                // moved.
                if !ctx.is_new() {
                    let address = Field::text("address", texts.text("connection.address"))
                        .value(receiver.address.to_string());
                    form = form.field(address);
                }
                let step = Field::number(
                    "volume_step",
                    texts.text("connection.step"),
                    receiver.volume_step,
                )
                .min(0.5)
                .max(5)
                .steps(0.5)
                .decimals(1)
                .unit(texts.text("connection.db"));
                let startup = Field::number(
                    "startup_volume",
                    texts.text("connection.startup"),
                    receiver.startup_volume,
                )
                .min(0)
                .max(98);
                let max = Field::number(
                    "max_volume",
                    texts.text("connection.max"),
                    receiver.max_volume,
                )
                .min(0)
                .max(98);
                Some(form.field(step).field(startup).field(max))
            }
            // Only for a receiver with more than the main zone.
            "zones" if receiver.zones.len() > 1 => {
                let note =
                    Field::label("info", texts.text("zones.label"), texts.text("zones.note"));
                let mut form = Form::new(texts.text("zones.title")).field(note);
                for (number, name) in receiver.zones.iter().enumerate() {
                    let label = texts.format("zones.zone", &Args::new().with("number", number + 1));
                    form = form.field(Field::text(format!("zone.{number}"), label).value(name));
                }
                Some(form)
            }
            _ => None,
        }
    }

    async fn apply_settings(
        &self,
        page: &str,
        mut receiver: Receiver,
        input: &InputValues,
    ) -> Result<Receiver, SetupError> {
        match page {
            "connection" => {
                // The address is on the page only when the receiver is configured from the
                // menu. A value that cannot be parsed shows the page again.
                if input.get("address").is_some() {
                    receiver.address = input.parse("address")?;
                }
                receiver.volume_step = input.parse("volume_step")?;
                let startup: u8 = input.parse("startup_volume")?;
                let max: u8 = input.parse("max_volume")?;
                // A check the page cannot do: the same page again, with the message.
                if startup > max {
                    let args = Args::new().with("max", max);
                    let message = self.texts.format("connection.too_loud", &args);
                    return Err(SetupError::invalid_input(message));
                }
                receiver.startup_volume = startup;
                receiver.max_volume = max;
            }
            "zones" => {
                // The fields `zone.0`, `zone.1`, … in their order.
                let mut zones: Vec<(usize, &str)> = input
                    .iter()
                    .filter_map(|(id, name)| {
                        let number = id.strip_prefix("zone.")?.parse().ok()?;
                        Some((number, name.trim()))
                    })
                    .collect();
                zones.sort_unstable();
                if zones.iter().any(|(_, name)| name.is_empty()) {
                    return Err(SetupError::invalid_input(self.texts.text("zones.empty")));
                }
                receiver.zones = zones.into_iter().map(|(_, name)| name.to_owned()).collect();
            }
            _ => {}
        }
        Ok(receiver)
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    ucr_integration::logging::init();

    let texts = texts()?;
    // The intro page says what the example does: the Remote keeps it until the version of
    // the driver changes.
    let intro = Field::label("info", texts.text("intro.label"), texts.text("intro.text"));
    let metadata = DriverMetadata::new(
        "setup-receiver-example",
        "Setup receiver example",
        env!("CARGO_PKG_VERSION"),
    )?
    // Its own port, so that several examples can run and be configured at once.
    .with_port(9104);
    let intro = Form::new(texts.text("intro.title")).field(intro);

    let receivers = DeviceStore::<Receiver>::open("receivers.json").await?;
    let flow = DeviceSetupFlow::new(ReceiverSetup { texts }, receivers.clone());
    // The intro page: what the example does, and the checkbox of the advanced setup.
    let metadata = metadata.with_setup_form(intro.field(flow.advanced_field()));
    let integration = Integration::builder(metadata).setup(flow).bind().await?;
    info!("listening on {}", integration.local_addr());

    // What the setup stored. `examples/devices.rs` shows a driver that adds its devices and
    // entities from it.
    tokio::spawn(async move {
        let mut changes = receivers.changes();
        while let Some(change) = changes.next().await {
            match change {
                DeviceChange::Added(r) => info!("receiver added: {}", r.name),
                DeviceChange::Updated { new, .. } => info!("receiver changed: {}", new.name),
                DeviceChange::Removed(r) => info!("receiver removed: {}", r.name),
                _ => {}
            }
        }
    });

    // Until Ctrl-C or SIGTERM.
    integration.run_until_shutdown().await?;
    Ok(())
}

/// The declared pages are plain functions: they are tested without a Remote.
#[cfg(test)]
mod tests {
    use ucr_integration::setup::SetupErrorKind;

    use super::*;

    fn setup() -> ReceiverSetup {
        ReceiverSetup {
            texts: texts().unwrap(),
        }
    }

    fn living_room() -> Receiver {
        let zones = ["Main", "Kitchen", "Terrace"];
        receiver("avr-living", "AVR 4000", [192, 168, 1, 51].into(), &zones)
    }

    #[test]
    fn a_receiver_with_one_zone_has_no_zones_page() {
        let setup = setup();
        let office = receiver(
            "avr-office",
            "AVR 1000",
            [192, 168, 1, 52].into(),
            &["Main"],
        );
        let new = SettingsContext::new(true, false);
        assert!(setup.settings_form("zones", &office, &new).is_none());
        assert!(setup.settings_form("zones", &living_room(), &new).is_some());
    }

    #[tokio::test]
    async fn a_startup_volume_above_the_maximum_is_rejected() {
        let input: InputValues = [
            ("volume_step", "1.5"),
            ("startup_volume", "60"),
            ("max_volume", "50"),
        ]
        .into_iter()
        .collect();
        let error = setup()
            .apply_settings("connection", living_room(), &input)
            .await
            .unwrap_err();
        assert_eq!(error.kind(), SetupErrorKind::InvalidInput);
    }

    #[tokio::test]
    async fn the_zones_keep_their_order() {
        let input: InputValues = [("zone.2", "Garden "), ("zone.0", "Main"), ("zone.1", "Bar")]
            .into_iter()
            .collect();
        let receiver = setup()
            .apply_settings("zones", living_room(), &input)
            .await
            .unwrap();
        assert_eq!(receiver.zones, ["Main", "Bar", "Garden"]);
    }
}
