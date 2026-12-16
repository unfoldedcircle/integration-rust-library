//! A standard setup flow whose pairing is a conversation, as for many streaming players: the
//! user enters a PIN the player shows, allows the Remote on the player's screen, and waits while
//! the player stores the pairing. The players are imaginary: two are "found in the network", the
//! PIN is `1234`, and the imaginary user forgets to allow the Remote the first time.
//!
//! What it shows:
//! - `without_address_entry`: the players are only found in the network, so the advanced
//!   setup does not offer to enter an address; the setup starts with the choice of the found
//!   players;
//! - `choice_field`: an own checkbox on the choice page, read in `pair` with
//!   `SetupUi::answers`;
//! - a `Found` type of its own, which `pair` turns into the stored device;
//! - the pages of a conversation through `SetupUi`: `ask`, `ask_again` for a wrong PIN,
//!   `confirm` with `Confirmation::error` to show a page again, and `wait_for`, a page that
//!   moves on by itself;
//! - `SetupUi::text` and `format`, the texts of the catalog given with `with_texts`;
//! - abort: the pairing mode of the player ends when the setup is aborted, because the value
//!   that holds it is dropped with the conversation;
//! - an own menu action for a player, `MenuAction::for_device`: the user chooses the player
//!   on the device page, and the action pairs it again and changes the stored player.
//!
//! Run it with `cargo run --example setup_media`, register it in the Remote as an external
//! integration with the URL `ws://<address of this computer>:9102` and start its setup. The
//! players are kept in `media_players.json`. The cookbook walks through this example in the
//! chapter "The examples":
//! <https://unfoldedcircle.github.io/integration-rust-sdk/setup/examples.html>

use std::time::Duration;

use serde::{Deserialize, Serialize};
use tracing::info;
use ucr_integration::config::{DeviceChange, DeviceConfig, DeviceStore};
use ucr_integration::i18n::{Args, Catalog};
use ucr_integration::setup::{
    Candidate, Confirmation, DeviceSetup, DeviceSetupFlow, Field, Form, MenuAction, Search,
    SetupError, SetupUi,
};
use ucr_integration::{DriverMetadata, Integration};

/// The PIN the imaginary players show.
const PIN: &str = "1234";
/// How many wrong PINs a player takes before it ends the pairing.
const TRIES: u32 = 3;

/// A media player as the driver stores it.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Player {
    id: String,
    name: String,
    address: String,
    /// What the pairing gave: the driver connects with it.
    credentials: String,
    /// Whether the volume keys change the volume of all connected speakers.
    global_volume: bool,
}

impl DeviceConfig for Player {
    fn id(&self) -> &str {
        &self.id
    }

    fn name(&self) -> &str {
        &self.name
    }
}

/// A player as the search found it, before it is paired.
struct Found {
    id: String,
    name: String,
    address: String,
}

/// A pairing with an imaginary player. The player is in pairing mode while the value lives:
/// dropping it ends the pairing mode, also when the setup is aborted.
struct Pairing {
    name: String,
    /// How often the user was asked to allow the Remote.
    asked_to_allow: u32,
}

impl Pairing {
    fn start(found: &Found) -> Self {
        info!("{} is in pairing mode", found.name);
        Self {
            name: found.name.clone(),
            asked_to_allow: 0,
        }
    }

    fn pin_is_right(&self, pin: &str) -> bool {
        pin == PIN
    }

    /// Whether the user allowed the Remote on the screen of the player. The imaginary user
    /// does it at the second time.
    fn allowed(&mut self) -> bool {
        self.asked_to_allow += 1;
        self.asked_to_allow > 1
    }

    /// Waits until the player has stored the pairing, and returns the credentials.
    async fn finish(&self) -> String {
        tokio::time::sleep(Duration::from_secs(3)).await;
        format!("credentials-of-{}", self.name)
    }
}

impl Drop for Pairing {
    fn drop(&mut self) {
        info!("{} left pairing mode", self.name);
    }
}

/// How a player is found and paired.
struct PlayerSetup {
    /// The texts of the example, from `examples/locales/setup_media`.
    texts: Catalog,
}

/// The conversation of a pairing: returns the credentials.
async fn pair_player(ui: &mut SetupUi, found: &Found) -> Result<String, SetupError> {
    info!(language = ui.language(), "pairing {}", found.name);
    let mut pairing = Pairing::start(found);
    let name = Args::new().with("name", found.name.as_str());

    // The PIN the player shows. A PIN is text: a number field would lose a leading zero.
    let note = Field::label("info", ui.text("pin.note"), ui.format("pin.text", &name));
    let pin = Field::text("pin", ui.text("pin.label")).pattern("^[0-9]{4}$");
    let form = Form::new(ui.text("pin.title"))
        .id("pin")
        .field(note)
        .field(pin);
    let mut input = ui.ask(form).await?;
    let mut tries = 1;
    while !pairing.pin_is_right(input.text("pin")?) {
        if tries == TRIES {
            return Err(SetupError::authorization(ui.text("pin.too_many")));
        }
        tries += 1;
        // The same form again, with the message. The Remote keeps what the user entered.
        input = ui.ask_again(ui.text("pin.wrong")).await?;
    }

    // The user allows the Remote on the screen of the player, then continues. Until the
    // player has seen it, the same page again with an error.
    let page = Confirmation::new(ui.text("allow.title"))
        .id("allow")
        .message(ui.format("allow.message", &name))
        .footer(ui.text("allow.footer"));
    ui.confirm(page.clone()).await?;
    while !pairing.allowed() {
        ui.confirm(page.clone().error(ui.text("allow.not_yet")))
            .await?;
    }

    // A page while the player stores the pairing: it moves on by itself.
    let page = Confirmation::new(ui.text("finish.title"))
        .id("finish")
        .message(ui.format("finish.message", &name));
    let credentials = ui.wait_for(page, pairing.finish()).await?;
    Ok(credentials)
}

impl DeviceSetup for PlayerSetup {
    type Device = Player;
    type Found = Found;

    async fn discover(&self, _search: &Search) -> Result<Vec<Candidate<Found>>, SetupError> {
        // A real driver searches the network with `search.discovery()`, see the module
        // `ucr_integration::discovery`. The imaginary network has two players.
        let found = [
            ("player-1", "Living room", "192.168.1.31"),
            ("player-2", "Bedroom", "192.168.1.32"),
        ];
        let candidate = |(id, name, address): (&str, &str, &str)| {
            let found = Found {
                id: id.to_owned(),
                name: name.to_owned(),
                address: address.to_owned(),
            };
            Candidate::new(id, format!("{name} ({address})"), found)
        };
        Ok(found.into_iter().map(candidate).collect())
    }

    async fn pair(&self, ui: &mut SetupUi, found: Found) -> Result<Player, SetupError> {
        let credentials = pair_player(ui, &found).await?;
        Ok(Player {
            id: found.id,
            name: found.name,
            address: found.address,
            credentials,
            // The own field of the choice page.
            global_volume: ui.answers().checked("global_volume"),
        })
    }

    fn menu_actions(&self) -> Vec<MenuAction> {
        vec![MenuAction::for_device(
            "pair_again",
            self.texts.text("menu.pair_again"),
        )]
    }

    async fn action(
        &self,
        ui: &mut SetupUi,
        action: &str,
        player: Option<Player>,
    ) -> Result<Option<Player>, SetupError> {
        let (Some(player), "pair_again") = (player, action) else {
            return Err(SetupError::not_supported());
        };
        let found = Found {
            id: player.id.clone(),
            name: player.name.clone(),
            address: player.address.clone(),
        };
        let credentials = pair_player(ui, &found).await?;
        // The library stores the player in place of the chosen one.
        Ok(Some(Player {
            credentials,
            ..player
        }))
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    ucr_integration::logging::init();

    let texts = Catalog::builder()
        .language("en_US", include_str!("locales/setup_media/en_US.json"))
        .language("de_DE", include_str!("locales/setup_media/de_DE.json"))
        .build()?;
    // The intro page says what the example does: the Remote keeps it until the version of
    // the driver changes.
    let intro = Field::label("info", texts.text("intro.label"), texts.text("intro.text"));
    let metadata = DriverMetadata::new(
        "setup-media-example",
        "Setup media example",
        env!("CARGO_PKG_VERSION"),
    )?
    // Its own port, so that several examples can run and be configured at once.
    .with_port(9102);
    let intro = Form::new(texts.text("intro.title")).field(intro);

    let players = DeviceStore::<Player>::open("media_players.json").await?;
    let global_volume = Field::checkbox("global_volume", texts.text("choice.global_volume"), true);
    let setup = PlayerSetup {
        texts: texts.clone(),
    };
    let flow = DeviceSetupFlow::new(setup, players.clone())
        .without_address_entry()
        .choice_field(global_volume)
        // `SetupUi::text` reads the texts of the conversation from it.
        .with_texts(&texts);
    // The intro page: what the example does, and the checkbox of the advanced setup.
    let metadata = metadata.with_setup_form(intro.field(flow.advanced_field()));
    let integration = Integration::builder(metadata).setup(flow).bind().await?;
    info!("listening on {}", integration.local_addr());

    // What the setup stored. `examples/devices.rs` shows a driver that adds its devices and
    // entities from it.
    tokio::spawn(async move {
        let mut changes = players.changes();
        while let Some(change) = changes.next().await {
            match change {
                DeviceChange::Added(player) => info!("player added: {}", player.name),
                DeviceChange::Updated { new, .. } => info!("player changed: {}", new.name),
                DeviceChange::Removed(player) => info!("player removed: {}", player.name),
                _ => {}
            }
        }
    });

    // Until Ctrl-C or SIGTERM.
    integration.run_until_shutdown().await?;
    Ok(())
}
