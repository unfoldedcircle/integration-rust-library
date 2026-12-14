//! The standard setup of a driver with a list of devices.

use std::future::Future;

use tracing::{error, warn};

use super::{AbortSignal, Field, Form, SetupContext, SetupError, SetupFlow};
use crate::Text;
use crate::config::{ConfigError, DeviceConfig, DeviceStore};
use crate::i18n::{Args, Catalog};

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
///
/// A panic in a method is caught as one of a [`SetupFlow`](super::SetupFlow): the setup ends with
/// an error the user sees. This needs unwinding: built with `panic = "abort"`, the driver ends instead.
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
    /// [`SetupContext::discovery`]). Devices that are configured already may be among them:
    /// when the user adds a device to the configured ones, the flow leaves them out; a first
    /// setup and a reset offer them, to set the same device up again.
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
    /// In a first setup and a reset, the configured devices are replaced only after this
    /// call, so the running driver is still connected to them meanwhile. A device that
    /// accepts one connection only, or that shows a PIN only to a new client, may need the
    /// driver to let go of it first. A device returned with the id of a configured one
    /// reaches the running driver as [`DeviceChange::Updated`](crate::config::DeviceChange::Updated)
    /// with the device as it was and as it is now.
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
    /// The device returned takes the place of the changed one, also with another id. An id
    /// of another configured device is refused as already configured. The device returned
    /// is stored as it is: what the running driver stored for this device while the user
    /// answered is overwritten.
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
/// - **A first setup** asks for an address that may stay empty, lets the user choose among
///   the devices the driver found, has the driver pair the device, and stores it in place of
///   all devices stored before.
/// - **A later setup** shows a menu with the configured devices: add a device, change or
///   remove the chosen one, start over as a first setup, or back up and restore the devices.
///   A device that the driver pairs with the id of another configured device is refused as
///   already configured. The backup is the list of devices as JSON, in the form
///   [`DeviceStore`] keeps them, shown in a text field to copy. A list that is pasted back
///   replaces all devices; a text that is not a list of devices, or has an id twice, is
///   refused and nothing changes.
///
/// The running driver learns of the result from the store, see
/// [`DeviceStore::changes`]. A setup that is aborted before its result is stored stores
/// nothing.
///
/// The texts of the pages come from the catalog of the library
/// ([`Catalog::library`]), in every language it has. Their keys start with
/// `setup.devices.`; [`with_texts`](Self::with_texts) changes single ones. The fields of the
/// pages have the ids that the setup flows of existing drivers use: `choice` and `action`
/// in the menu, `address`, `choice` for the found devices, and `config` for the backup.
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
    texts: Catalog,
    /// The log output, whose level the menu offers.
    #[cfg(feature = "logging")]
    log: Option<crate::logging::LogHandle>,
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
const BACKUP_RESTORE: &str = "backup_restore";
/// The checkbox of the menu for the expert settings, and the field of the log level.
#[cfg(feature = "logging")]
const EXPERT: &str = "expert";
#[cfg(feature = "logging")]
const LOG_LEVEL: &str = "log_level";

impl<S: DeviceSetup> DeviceSetupFlow<S> {
    /// The flow that sets devices up with `setup` and keeps them in `devices`.
    pub fn new(setup: S, devices: DeviceStore<S::Device>) -> Self {
        Self {
            setup,
            devices,
            texts: Catalog::library(),
            #[cfg(feature = "logging")]
            log: None,
        }
    }

    /// Offers the log level as an expert setting. The menu of a later setup then has a
    /// checkbox `expert`; when the user ticks it, the setup shows the expert settings instead
    /// of doing the chosen action. There the user can override the default log level, or set
    /// it back (see [`LogHandle::override_level`](crate::logging::LogHandle::override_level)).
    ///
    /// ```no_run
    /// # use ucr_integration::setup::{DeviceSetup, DeviceSetupFlow};
    /// # fn example<S: DeviceSetup>(tv_setup: S, devices: ucr_integration::config::DeviceStore<S::Device>) {
    /// let log = ucr_integration::logging::init();
    /// let flow = DeviceSetupFlow::new(tv_setup, devices).with_log_level(log);
    /// # }
    /// ```
    #[cfg(feature = "logging")]
    #[must_use]
    pub fn with_log_level(mut self, log: crate::logging::LogHandle) -> Self {
        self.log = Some(log);
        self
    }

    /// Takes the texts of the pages from `texts` where it has their keys, and from the
    /// library otherwise. The keys are those of `locales/en_US.json` of the library under
    /// `setup.devices`: `setup.devices.address.note`, for example, is the note about the
    /// address, which a driver may want to word for its devices.
    #[must_use]
    pub fn with_texts(mut self, texts: &Catalog) -> Self {
        self.texts = texts.over(&Catalog::library());
        self
    }

    /// A text of the pages, by its key below `setup.devices`.
    fn text(&self, key: &str) -> Text {
        self.texts.text(&format!("setup.devices.{key}"))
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
        let mut actions = vec![(ADD, self.text("menu.add"))];
        if devices.is_empty() {
            // A dropdown needs an item.
            choices.push((String::new(), "---".into()));
        } else {
            if S::RECONFIGURES {
                actions.insert(0, (CONFIGURE, self.text("menu.configure")));
            }
            actions.push((REMOVE, self.text("menu.remove")));
            actions.push((RESET, self.text("menu.reset")));
        }
        actions.push((BACKUP_RESTORE, self.text("menu.backup_restore")));

        // The first item of each is selected.
        let choice = Field::dropdown("choice", self.text("menu.devices"), choices);
        let action = Field::dropdown("action", self.text("menu.action"), actions);
        let form = Form::new(self.text("menu.title"))
            .field(choice)
            .field(action);
        #[cfg(feature = "logging")]
        let form = match self.log {
            Some(_) => form.field(Field::checkbox(EXPERT, self.text("expert.title"), false)),
            None => form,
        };
        let input = ctx.ask(form).await?;
        #[cfg(feature = "logging")]
        if let Some(log) = self.log.as_ref().filter(|_| input.checked(EXPERT)) {
            return self.expert(ctx, log).await;
        }

        let chosen = || {
            let device = input
                .text("choice")
                .ok()
                .and_then(|id| self.devices.get(id));
            device.ok_or_else(|| SetupError::invalid_input(self.text("error.not_in_list")))
        };
        match input.text("action")? {
            ADD => self.add(ctx, true).await,
            BACKUP_RESTORE => self.backup_restore(ctx).await,
            RESET => self.add(ctx, false).await,
            REMOVE => {
                let device = chosen()?;
                let removed = async { self.devices.remove(device.id()).await.map(|_| ()) };
                self.store(ctx, removed).await
            }
            CONFIGURE if S::RECONFIGURES => {
                let device = chosen()?;
                let id = device.id().to_owned();
                let abort = ctx.abort_signal();
                let reconfigure = self.setup.reconfigure(ctx, device);
                let device = unless_aborted(&abort, reconfigure).await?;
                if device.id() != id && self.devices.contains(device.id()) {
                    warn!(
                        chosen = id,
                        returned = device.id(),
                        "the changed device has the id of another configured device"
                    );
                    return Err(SetupError::already_configured());
                }
                self.store(ctx, self.devices.replace_one(&id, device)).await
            }
            _ => Err(SetupError::invalid_input(self.text("error.not_in_list"))),
        }
    }

    /// Shows the devices as JSON, to copy as a backup. A list that comes back changed
    /// replaces them; a text that is not a list of devices is refused and nothing changes.
    async fn backup_restore(&self, ctx: &mut SetupContext) -> Result<(), SetupError> {
        let current = self.devices.all();
        let text = serde_json::to_string_pretty(&current).map_err(|error| {
            error!(%error, "the devices of the driver cannot be written as JSON");
            SetupError::other(self.texts.text("setup.error.unexpected"))
        })?;
        let form = |text: String| {
            let info = Field::label("info", self.text("backup.label"), self.text("backup.note"));
            let config = Field::textarea("config", self.text("backup.config")).value(text);
            Form::new(self.text("backup.title"))
                .field(info)
                .field(config)
        };
        let mut input = ctx.ask(form(text)).await?;
        loop {
            let text = input.get("config").unwrap_or_default().to_owned();
            let error = match serde_json::from_str::<Vec<S::Device>>(&text) {
                // The position only: the text holds credentials.
                Err(error) => self.texts.format(
                    "setup.devices.error.not_a_backup",
                    &Args::new()
                        .with("line", error.line())
                        .with("column", error.column()),
                ),
                // Its entities could not be named.
                Ok(devices) if devices.iter().any(|d| d.id().is_empty()) => {
                    self.text("error.empty_id")
                }
                Ok(devices) if has_an_id_twice(&devices) => self.text("error.id_twice"),
                Ok(devices) if devices == current => return Ok(()),
                Ok(devices) => return self.store(ctx, self.devices.replace(devices)).await,
            };
            input = ctx.ask_again(form(text), error).await?;
        }
    }

    /// Shows the expert settings: the log level, to override the default level or to set
    /// it back.
    #[cfg(feature = "logging")]
    async fn expert(
        &self,
        ctx: &mut SetupContext,
        log: &crate::logging::LogHandle,
    ) -> Result<(), SetupError> {
        let default = self.texts.format(
            "setup.devices.expert.default",
            &Args::new().with("level", log.default_level().to_string()),
        );
        let level = log.override_field(LOG_LEVEL, self.text("expert.log_level"), default);
        let note = Field::label("info", self.text("expert.title"), self.text("expert.note"));
        let form = Form::new(self.text("expert.title"))
            .field(note)
            .field(level);
        let input = ctx.ask(form).await?;
        let level = crate::logging::parse_override(input.text(LOG_LEVEL)?)
            .map_err(|_| SetupError::invalid_input(self.text("error.not_in_list")))?;
        if ctx.is_aborted() {
            return Err(SetupError::aborted());
        }
        log.override_level(level).await.map_err(|error| {
            error!(%error, "the log level cannot be stored");
            SetupError::other(self.text("error.not_stored"))
        })
    }

    /// Finds, pairs and stores a device. `to_others`: the device is added to the configured
    /// devices, which must not be added again; otherwise it replaces them all.
    async fn add(&self, ctx: &mut SetupContext, to_others: bool) -> Result<(), SetupError> {
        let address = if S::ASKS_ADDRESS {
            let form = Form::new(self.text("address.title"))
                .field(Field::label(
                    "info",
                    self.text("address.search"),
                    self.text("address.note"),
                ))
                .field(Field::text("address", self.text("address.label")));
            let input = ctx.ask(form).await?;
            let address = input.get("address").unwrap_or_default().trim();
            (!address.is_empty()).then(|| address.to_owned())
        } else {
            None
        };

        let abort = ctx.abort_signal();
        let discover = self.setup.discover(ctx, address.as_deref());
        let mut candidates = unless_aborted(&abort, discover).await?;
        if candidates.is_empty() {
            return Err(SetupError::not_found(self.text("error.none_found")));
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
            let choice = Field::dropdown("choice", self.text("choice.label"), items);
            let form = Form::new(self.text("choice.title")).field(choice);
            let input = ctx.ask(form).await?;
            let id = input.text("choice")?;
            let chosen = candidates.iter().position(|candidate| candidate.id == id);
            chosen.ok_or_else(|| SetupError::invalid_input(self.text("error.not_in_list")))?
        };
        let Candidate {
            id: candidate,
            found,
            ..
        } = candidates.swap_remove(chosen);

        let device = unless_aborted(&abort, self.setup.pair(ctx, found)).await?;
        if !to_others {
            return self.store(ctx, self.devices.replace(vec![device])).await;
        }
        if self.devices.contains(device.id()) {
            warn!(
                chosen = candidate,
                paired = device.id(),
                "the paired device has the id of a configured device"
            );
            return Err(SetupError::already_configured());
        }
        self.store(ctx, self.devices.add_or_update(device)).await
    }

    /// Changes the stored devices, unless the setup was aborted meanwhile.
    async fn store(
        &self,
        ctx: &SetupContext,
        change: impl Future<Output = Result<(), ConfigError>>,
    ) -> Result<(), SetupError> {
        if ctx.is_aborted() {
            return Err(SetupError::aborted());
        }
        change.await.map_err(|error| {
            error!(%error, "the devices of the driver cannot be stored");
            SetupError::other(self.text("error.not_stored"))
        })
    }
}

impl<S: DeviceSetup> SetupFlow for DeviceSetupFlow<S> {
    async fn run(&self, mut ctx: SetupContext) -> Result<(), SetupError> {
        if ctx.reconfigure() {
            return self.menu(&mut ctx).await;
        }
        // The devices of an earlier setup are replaced once the new one is paired.
        self.add(&mut ctx, false).await
    }
}

/// Whether two of the devices have the same id.
fn has_an_id_twice<D: DeviceConfig>(devices: &[D]) -> bool {
    let mut ids = std::collections::HashSet::new();
    !devices.iter().all(|device| ids.insert(device.id()))
}

/// The result of the work, or the error aborted as soon as the setup is aborted.
async fn unless_aborted<T>(
    abort: &AbortSignal,
    work: impl Future<Output = Result<T, SetupError>>,
) -> Result<T, SetupError> {
    tokio::select! {
        biased;
        () = abort.aborted() => Err(SetupError::aborted()),
        result = work => result,
    }
}
