//! The smallest standard setup flow: one TV with a pre-shared key and one settings page. The
//! TV is imaginary: it is "found in the network" at 192.0.2.10, answers at any other IPv4
//! address the user enters in the advanced setup, and its key is `0000`.
//!
//! What it shows:
//! - `DeviceSetupFlow::single_device`: the driver has one TV, and the menu of a later setup has
//!   no `add` and no `remove`, and no device page follows an action;
//! - a pre-search page, `DeviceSetup::search_form`, for the pre-shared key the search needs;
//!   on the address page of the advanced setup its field follows the address;
//! - `discover` that rejects what the user entered: the pre-search or the address page is
//!   shown again with the message;
//! - a pairing without pages: `pair` returns the TV at once;
//! - one settings page, the default of `SETTINGS_PAGES`, after the pairing and from the menu;
//! - `with_texts`: an own text for a page of the library.
//!
//! Run it with `cargo run --example setup_tv`, register it in the Remote as an external
//! integration with the URL `ws://<address of this computer>:9101` and start its setup. Start
//! the setup again to configure the TV, set it up again, or back it up. The TV is kept in
//! `tv.json`. The cookbook walks through this example in the chapter "The examples":
//! <https://unfoldedcircle.github.io/integration-rust-sdk/setup/examples.html>

use std::net::Ipv4Addr;

use serde::{Deserialize, Serialize};
use tracing::info;
use ucr_integration::config::{DeviceChange, DeviceConfig, DeviceStore};
use ucr_integration::i18n::Catalog;
use ucr_integration::setup::{
    Candidate, DeviceSetup, DeviceSetupFlow, Field, Form, InputValues, Search, SearchContext,
    SettingsContext, SetupError, SetupUi,
};
use ucr_integration::{DriverMetadata, Integration};

/// The pre-shared key of the imaginary TV.
const KEY: &str = "0000";

/// The TV as the driver stores it.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Tv {
    id: String,
    name: String,
    address: Ipv4Addr,
    key: String,
    wake_on_lan: bool,
}

impl DeviceConfig for Tv {
    fn id(&self) -> &str {
        &self.id
    }

    fn name(&self) -> &str {
        &self.name
    }
}

/// How the TV is found and configured.
struct TvSetup {
    /// The texts of the example, from `examples/locales/setup_tv`.
    texts: Catalog,
}

impl DeviceSetup for TvSetup {
    type Device = Tv;
    type Found = Tv;

    fn search_form(&self, _ctx: &SearchContext) -> Option<Form> {
        let texts = &self.texts;
        let key = Field::password("key", texts.text("search.key")).pattern("^[0-9]{4}$");
        Some(Form::new(texts.text("search.title")).field(key))
    }

    async fn discover(&self, search: &Search) -> Result<Vec<Candidate<Tv>>, SetupError> {
        // An error of invalid input shows the address or the pre-search page again with its
        // message.
        let address: Ipv4Addr = match search.address() {
            Some(address) => address
                .parse()
                .map_err(|_| SetupError::invalid_input(self.texts.text("error.not_an_address")))?,
            // A real driver searches the network with `search.discovery()`.
            None => Ipv4Addr::new(192, 0, 2, 10),
        };
        // The value of the pre-search page. A real driver asks the TV with it.
        if search.values().get("key") != Some(KEY) {
            return Err(SetupError::invalid_input(
                self.texts.text("error.wrong_key"),
            ));
        }
        let tv = Tv {
            id: format!("tv-{address}"),
            // The name the imaginary TV reports.
            name: "Living room TV".to_owned(),
            address,
            key: KEY.to_owned(),
            wake_on_lan: false,
        };
        // One TV: the library shows it for a choice, or none for the one at an entered address.
        Ok(vec![Candidate::new(tv.id.clone(), tv.name.clone(), tv)])
    }

    async fn pair(&self, _ui: &mut SetupUi, tv: Tv) -> Result<Tv, SetupError> {
        // No pairing: the key was all the TV needs.
        Ok(tv)
    }

    fn settings_form(&self, _page: &str, tv: &Tv, _ctx: &SettingsContext) -> Option<Form> {
        let texts = &self.texts;
        // The pattern keeps the user from leaving the name empty.
        let name = Field::text("name", texts.text("settings.name"))
            .value(&tv.name)
            .pattern(r".*\S.*");
        let wake = Field::checkbox("wake_on_lan", texts.text("settings.wake"), tv.wake_on_lan);
        let form = Form::new(texts.text("settings.title")).field(name);
        Some(form.field(wake))
    }

    async fn apply_settings(
        &self,
        _page: &str,
        mut tv: Tv,
        input: &InputValues,
    ) -> Result<Tv, SetupError> {
        tv.name = input.text("name")?.trim().to_owned();
        tv.wake_on_lan = input.checked("wake_on_lan");
        Ok(tv)
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    ucr_integration::logging::init();

    let texts = Catalog::builder()
        .language("en_US", include_str!("locales/setup_tv/en_US.json"))
        .language("de_DE", include_str!("locales/setup_tv/de_DE.json"))
        .build()?;
    // The intro page says what the example does: the Remote keeps it until the version of
    // the driver changes.
    let intro = Field::label("info", texts.text("intro.label"), texts.text("intro.text"));
    let metadata = DriverMetadata::new(
        "setup-tv-example",
        "Setup TV example",
        env!("CARGO_PKG_VERSION"),
    )?
    // Its own port, so that several examples can run and be configured at once.
    .with_port(9101);
    let intro = Form::new(texts.text("intro.title")).field(intro);

    let tvs = DeviceStore::<Tv>::open("tv.json").await?;
    let setup = TvSetup {
        texts: texts.clone(),
    };
    let flow = DeviceSetupFlow::new(setup, tvs.clone())
        .single_device()
        // The catalog has its own note for the address page, `setup.devices.address.note`.
        .with_texts(&texts);
    // The intro page: what the example does, and the checkbox of the advanced setup.
    let metadata = metadata.with_setup_form(intro.field(flow.advanced_field()));
    let integration = Integration::builder(metadata).setup(flow).bind().await?;
    info!("listening on {}", integration.local_addr());

    // What the setup stored. `examples/devices.rs` shows a driver that adds its devices and
    // entities from it.
    tokio::spawn(async move {
        let mut changes = tvs.changes();
        while let Some(change) = changes.next().await {
            match change {
                DeviceChange::Added(tv) => info!("TV added: {}", tv.name),
                DeviceChange::Updated { new, .. } => info!("TV changed: {}", new.name),
                DeviceChange::Removed(tv) => info!("TV removed: {}", tv.name),
                _ => {}
            }
        }
    });

    // Until Ctrl-C or SIGTERM.
    integration.run_until_shutdown().await?;
    Ok(())
}
