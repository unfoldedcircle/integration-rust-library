//! The standard setup of a driver with a list of devices.

use std::future::Future;

use tokio_util::sync::CancellationToken;
use tracing::error;

use super::{Field, Form, SetupContext, SetupError, SetupFlow};
use crate::Text;
use crate::config::{ConfigError, DeviceConfig, DeviceStore};

/// A device a user can set up, as [`DeviceSetup::discover`] found it.
#[derive(Debug, Clone)]
pub struct Candidate<T> {
    id: String,
    label: Text,
    found: T,
}

impl<T> Candidate<T> {
    /// A device with the [id](DeviceConfig::id) it will have when it is configured, the
    /// text the user chooses it by, and what [`DeviceSetup::pair`] needs to set it up.
    ///
    /// The id tells whether the device is configured already.
    pub fn new(id: impl Into<String>, label: impl Into<Text>, found: T) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            found,
        }
    }
}

/// The part of the setup that differs from driver to driver: how a device is found and how
/// it is paired. [`DeviceSetupFlow`] makes the setup flow of the driver from it.
///
/// ```
/// use serde::{Deserialize, Serialize};
/// use ucr_integration::config::DeviceConfig;
/// use ucr_integration::setup::{Candidate, DeviceSetup, Field, Form, SetupContext, SetupError};
///
/// #[derive(Clone, PartialEq, Serialize, Deserialize)]
/// struct Tv { id: String, name: String, address: String, key: String }
///
/// impl DeviceConfig for Tv {
///     fn id(&self) -> &str { &self.id }
///     fn name(&self) -> &str { &self.name }
/// }
///
/// # async fn search() -> Vec<(String, String, String)> { Vec::new() }
/// # async fn probe(_: &str) -> Option<(String, String, String)> { None }
/// # async fn pair(_: &str, _: &str) -> Option<String> { None }
/// struct TvSetup;
///
/// impl DeviceSetup for TvSetup {
///     type Device = Tv;
///     /// The id, the name and the address of a TV.
///     type Found = (String, String, String);
///
///     async fn discover(
///         &self,
///         _ctx: &SetupContext,
///         address: Option<&str>,
///     ) -> Result<Vec<Candidate<Self::Found>>, SetupError> {
///         let found = match address {
///             Some(address) => probe(address).await.into_iter().collect(),
///             None => search().await,
///         };
///         let candidate = |tv: (String, String, String)| {
///             Candidate::new(tv.0.clone(), format!("{} ({})", tv.1, tv.2), tv)
///         };
///         Ok(found.into_iter().map(candidate).collect())
///     }
///
///     async fn pair(
///         &self,
///         ctx: &mut SetupContext,
///         (id, name, address): Self::Found,
///     ) -> Result<Tv, SetupError> {
///         let form = Form::new("Pairing").field(Field::text("pin", "PIN shown on the TV"));
///         let mut input = ctx.ask(form.clone()).await?;
///         loop {
///             if let Some(key) = pair(&address, input.text("pin")?).await {
///                 return Ok(Tv { id, name, address, key });
///             }
///             input = ctx.ask_again(form.clone(), "Wrong PIN").await?;
///         }
///     }
/// }
/// ```
pub trait DeviceSetup: Send + Sync + 'static {
    /// A configured device, as the driver stores it.
    type Device: DeviceConfig;

    /// What [`discover`](Self::discover) knows of a device and [`pair`](Self::pair) needs.
    type Found: Send + 'static;

    /// Whether the user is asked for an address before the search. A driver whose devices
    /// are always found in the network sets it to `false`.
    const ASKS_ADDRESS: bool = true;

    /// Whether the driver can change a configured device, with
    /// [`reconfigure`](Self::reconfigure). The menu then offers it.
    const RECONFIGURES: bool = false;

    /// The devices the user can set up: the device at the address the user entered, or
    /// with `None` the devices in the network (see
    /// [`SetupContext::discovery`]). Devices that are configured already may be among them;
    /// the flow leaves them out.
    ///
    /// The call is dropped when the setup is aborted.
    fn discover(
        &self,
        ctx: &SetupContext,
        address: Option<&str>,
    ) -> impl Future<Output = Result<Vec<Candidate<Self::Found>>, SetupError>> + Send;

    /// Sets the device up that the user chose, asking the user what it takes, and returns
    /// the device as it is stored.
    ///
    /// The call is dropped when the setup is aborted: what has to end with it, such as a
    /// pairing mode of the device, belongs in a value that ends it when dropped.
    fn pair(
        &self,
        ctx: &mut SetupContext,
        found: Self::Found,
    ) -> impl Future<Output = Result<Self::Device, SetupError>> + Send;

    /// Changes a configured device, asking the user for its new settings, and returns the
    /// device as it is stored from now on. Called only with [`RECONFIGURES`](Self::RECONFIGURES).
    ///
    /// A device that is returned with another id replaces the device with that id.
    fn reconfigure(
        &self,
        ctx: &mut SetupContext,
        device: Self::Device,
    ) -> impl Future<Output = Result<Self::Device, SetupError>> + Send {
        let _ = (ctx, device);
        async { Err(SetupError::not_supported()) }
    }
}

/// The setup flow of a driver with a list of devices, made from its [`DeviceSetup`]. Give
/// it to [`IntegrationBuilder::setup`](crate::IntegrationBuilder::setup).
///
/// - **A first setup** empties the list, asks for an address that may stay empty, lets the
///   user choose among the devices the driver found, has the driver pair the device and
///   stores it.
/// - **A later setup** shows a menu with the configured devices: add a device, change or
///   remove the chosen one, or start over.
///
/// The running driver learns of the result from the store, see
/// [`DeviceStore::changes`]. Nothing is stored for a setup that is aborted.
///
/// The pages are in English, German and French. Their fields have the ids that the setup
/// flows of existing drivers use: `choice` and `action` in the menu, `address`, and
/// `choice` for the found devices.
///
/// ```no_run
/// use ucr_integration::config::DeviceStore;
/// use ucr_integration::setup::{DeviceSetup, DeviceSetupFlow};
/// use ucr_integration::{DriverMetadata, Integration};
///
/// # async fn example<S: DeviceSetup>(
/// #     metadata: DriverMetadata, tv_setup: S,
/// # ) -> Result<(), Box<dyn std::error::Error>> {
/// let devices = DeviceStore::open("devices.json").await?;
/// let flow = DeviceSetupFlow::new(tv_setup, devices.clone());
/// let integration = Integration::builder(metadata).setup(flow).bind().await?;
/// // Follow `devices.changes()` to add and remove the devices of the running driver.
/// # Ok(())
/// # }
/// ```
pub struct DeviceSetupFlow<S: DeviceSetup> {
    setup: S,
    devices: DeviceStore<S::Device>,
}

impl<S: DeviceSetup> std::fmt::Debug for DeviceSetupFlow<S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DeviceSetupFlow")
            .field("devices", &self.devices)
            .finish_non_exhaustive()
    }
}

/// What the user chose in the menu.
const ADD: &str = "add";
const CONFIGURE: &str = "configure";
const REMOVE: &str = "remove";
const RESET: &str = "reset";

impl<S: DeviceSetup> DeviceSetupFlow<S> {
    /// The flow that sets devices up with `setup` and keeps them in `devices`.
    pub fn new(setup: S, devices: DeviceStore<S::Device>) -> Self {
        Self { setup, devices }
    }

    /// Shows the menu of a later setup and does what the user chose.
    async fn menu(&self, ctx: &mut SetupContext) -> Result<(), SetupError> {
        let devices = self.devices.all();
        let mut choices: Vec<(String, Text)> = devices
            .iter()
            .map(|d| {
                (
                    d.id().to_owned(),
                    format!("{} ({})", d.name(), d.id()).into(),
                )
            })
            .collect();
        let mut actions = vec![(ADD, texts::add())];
        if devices.is_empty() {
            // A dropdown needs an item.
            choices.push((String::new(), "---".into()));
        } else {
            if S::RECONFIGURES {
                actions.insert(0, (CONFIGURE, texts::configure()));
            }
            actions.push((REMOVE, texts::remove()));
            actions.push((RESET, texts::reset()));
        }
        // The first item of each is selected.
        let choice = Field::dropdown("choice", texts::configured_devices(), choices);
        let action = Field::dropdown("action", texts::action(), actions);
        let form = Form::new(texts::configuration_mode())
            .field(choice)
            .field(action);
        let input = ctx.ask(form).await?;

        let chosen = || {
            let device = input
                .text("choice")
                .ok()
                .and_then(|id| self.devices.get(id));
            device.ok_or_else(|| SetupError::invalid_input(texts::not_in_the_list()))
        };
        match input.text("action")? {
            ADD => self.add(ctx, true).await,
            RESET => {
                self.store(ctx, self.devices.clear()).await?;
                self.add(ctx, false).await
            }
            REMOVE => {
                let device = chosen()?;
                let removed = async { self.devices.remove(device.id()).await.map(|_| ()) };
                self.store(ctx, removed).await
            }
            CONFIGURE if S::RECONFIGURES => {
                let device = chosen()?;
                let aborted = ctx.abort_token();
                let reconfigure = self.setup.reconfigure(ctx, device);
                let device = unless_aborted(&aborted, reconfigure).await?;
                self.store(ctx, self.devices.add_or_update(device)).await
            }
            _ => Err(SetupError::invalid_input(texts::not_in_the_list())),
        }
    }

    /// Finds, pairs and stores a device. `to_others`: there are configured devices, which
    /// must not be added again.
    async fn add(&self, ctx: &mut SetupContext, to_others: bool) -> Result<(), SetupError> {
        let address = if S::ASKS_ADDRESS {
            let form = Form::new(texts::setup_mode())
                .field(Field::label("info", texts::search(), texts::address_note()))
                .field(Field::text("address", texts::address()));
            let input = ctx.ask(form).await?;
            let address = input.get("address").unwrap_or_default().trim();
            (!address.is_empty()).then(|| address.to_owned())
        } else {
            None
        };

        let aborted = ctx.abort_token();
        let discover = self.setup.discover(ctx, address.as_deref());
        let mut candidates = unless_aborted(&aborted, discover).await?;
        if candidates.is_empty() {
            return Err(SetupError::not_found(texts::none_found()));
        }
        if to_others {
            candidates.retain(|candidate| !self.devices.contains(&candidate.id));
            if candidates.is_empty() {
                return Err(SetupError::already_configured());
            }
        }

        // No choice to make for the one device at the address the user entered.
        let chosen = if address.is_some() && candidates.len() == 1 {
            0
        } else {
            let items = candidates.iter().map(|c| (c.id.clone(), c.label.clone()));
            let choice = Field::dropdown("choice", texts::device(), items);
            let form = Form::new(texts::select_device()).field(choice);
            let input = ctx.ask(form).await?;
            let id = input.text("choice")?;
            let chosen = candidates.iter().position(|candidate| candidate.id == id);
            chosen.ok_or_else(|| SetupError::invalid_input(texts::not_in_the_list()))?
        };
        let found = candidates.swap_remove(chosen).found;

        let device = unless_aborted(&aborted, self.setup.pair(ctx, found)).await?;
        self.store(ctx, self.devices.add_or_update(device)).await
    }

    /// Changes the stored devices, unless the setup was aborted meanwhile.
    async fn store(
        &self,
        ctx: &SetupContext,
        change: impl Future<Output = Result<(), ConfigError>>,
    ) -> Result<(), SetupError> {
        if ctx.abort_token().is_cancelled() {
            return Err(SetupError::aborted());
        }
        change.await.map_err(|error| {
            error!(%error, "the devices of the driver cannot be stored");
            SetupError::other(texts::not_stored())
        })
    }
}

impl<S: DeviceSetup> SetupFlow for DeviceSetupFlow<S> {
    async fn run(&self, mut ctx: SetupContext) -> Result<(), SetupError> {
        if ctx.reconfigure() {
            return self.menu(&mut ctx).await;
        }
        // A driver that is set up for the first time starts with no devices.
        self.store(&ctx, self.devices.clear()).await?;
        self.add(&mut ctx, false).await
    }
}

/// The result of the work, or the error aborted as soon as the setup is aborted.
async fn unless_aborted<T>(
    aborted: &CancellationToken,
    work: impl Future<Output = Result<T, SetupError>>,
) -> Result<T, SetupError> {
    tokio::select! {
        biased;
        () = aborted.cancelled() => Err(SetupError::aborted()),
        result = work => result,
    }
}

/// The texts of the pages.
mod texts {
    use crate::Text;

    fn text(en: &str, de: &str, fr: &str) -> Text {
        Text::en(en).with("de", de).with("fr", fr)
    }

    pub(super) fn configuration_mode() -> Text {
        text(
            "Configuration mode",
            "Konfigurationsmodus",
            "Mode de configuration",
        )
    }

    pub(super) fn configured_devices() -> Text {
        text(
            "Configured devices",
            "Konfigurierte Geräte",
            "Appareils configurés",
        )
    }

    pub(super) fn action() -> Text {
        text("Action", "Aktion", "Action")
    }

    pub(super) fn add() -> Text {
        text(
            "Add a new device",
            "Neues Gerät hinzufügen",
            "Ajouter un nouvel appareil",
        )
    }

    pub(super) fn configure() -> Text {
        text(
            "Configure the selected device",
            "Ausgewähltes Gerät konfigurieren",
            "Configurer l'appareil sélectionné",
        )
    }

    pub(super) fn remove() -> Text {
        text(
            "Remove the selected device",
            "Ausgewähltes Gerät entfernen",
            "Supprimer l'appareil sélectionné",
        )
    }

    pub(super) fn reset() -> Text {
        text(
            "Reset the configuration and set up again",
            "Konfiguration zurücksetzen und neu einrichten",
            "Réinitialiser la configuration et recommencer",
        )
    }

    pub(super) fn setup_mode() -> Text {
        text("Setup mode", "Einrichtungsmodus", "Mode d'installation")
    }

    pub(super) fn search() -> Text {
        text("Search", "Suche", "Recherche")
    }

    pub(super) fn address_note() -> Text {
        text(
            "Leave the address empty to search for devices in the network.",
            "Adresse leer lassen, um Geräte im Netzwerk zu suchen.",
            "Laissez l'adresse vide pour rechercher les appareils sur le réseau.",
        )
    }

    pub(super) fn address() -> Text {
        text("Address", "Adresse", "Adresse")
    }

    pub(super) fn select_device() -> Text {
        text(
            "Select your device",
            "Gerät auswählen",
            "Sélectionnez votre appareil",
        )
    }

    pub(super) fn device() -> Text {
        text("Device", "Gerät", "Appareil")
    }

    pub(super) fn none_found() -> Text {
        text(
            "No device was found.",
            "Es wurde kein Gerät gefunden.",
            "Aucun appareil n'a été trouvé.",
        )
    }

    pub(super) fn not_in_the_list() -> Text {
        text(
            "This choice is not in the list.",
            "Diese Auswahl ist nicht in der Liste.",
            "Ce choix ne figure pas dans la liste.",
        )
    }

    pub(super) fn not_stored() -> Text {
        text(
            "The configuration could not be stored.",
            "Die Konfiguration konnte nicht gespeichert werden.",
            "La configuration n'a pas pu être enregistrée.",
        )
    }
}
