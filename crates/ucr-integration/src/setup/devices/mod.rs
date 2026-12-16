//! The standard setup of a driver with a list of devices.
//!
//! - `frame`: the route through the named steps, a state machine;
//! - `runner`: does the work of each step and feeds the result to the frame;
//! - `ui`: what the driver gets: the search, the pages of a conversation, its menu actions.

mod frame;
mod runner;
mod ui;

use std::future::Future;

pub use self::ui::{MenuAction, Search, SettingsContext, SetupUi};
use super::{Field, Form, InputValues, SetupContext, SetupError, SetupFlow};
use crate::Text;
use crate::config::{DeviceConfig, DeviceStore};
use crate::i18n::Catalog;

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

/// The part of the setup that differs from driver to driver: how a device is found, paired and
/// configured. [`DeviceSetupFlow`] makes the setup flow of the driver from it.
///
/// The flow has three kinds of page:
///
/// | Kind | Pages | Built by | Shown, shown again and aborted by |
/// |---|---|---|---|
/// | Library page | menu, device, search, choice, backup, log level | the library; the driver adds fields with [`DeviceSetupFlow::search_field`] and [`choice_field`](DeviceSetupFlow::choice_field) | the library |
/// | Declared page | the settings pages, named in [`SETTINGS_PAGES`](Self::SETTINGS_PAGES) | the driver: [`settings_form`](Self::settings_form) and [`apply_settings`](Self::apply_settings) | the library |
/// | Conversation | the pages of [`pair`](Self::pair) and [`action`](Self::action) | the driver, through [`SetupUi`] | the driver, through [`SetupUi`] |
///
/// [`discover`](Self::discover) shows no page: it finds the devices for the search the user
/// entered. [`menu_actions`](Self::menu_actions) adds the driver's own entries to the menu.
/// The driver never stores: the flow stores the devices at the end, and only if the setup was
/// not aborted.
///
/// A receiver that needs no pairing and has two settings pages, the second only for a
/// receiver with zones:
///
/// ```
/// use serde::{Deserialize, Serialize};
/// use ucr_integration::config::DeviceConfig;
/// use ucr_integration::setup::{
///     Candidate, DeviceSetup, Field, Form, InputValues, Search, SettingsContext, SetupError,
///     SetupUi,
/// };
///
/// #[derive(Clone, PartialEq, Serialize, Deserialize)]
/// struct Receiver { id: String, name: String, address: String, zones: u8, volume_step: u8 }
///
/// impl DeviceConfig for Receiver {
///     fn id(&self) -> &str { &self.id }
///     fn name(&self) -> &str { &self.name }
/// }
///
/// # async fn probe(_: &str) -> Option<Receiver> { None }
/// # async fn scan(_: ucr_integration::discovery::Discovery) -> Vec<Receiver> { Vec::new() }
/// struct ReceiverSetup;
///
/// impl DeviceSetup for ReceiverSetup {
///     type Device = Receiver;
///     type Found = Receiver;
///     const SETTINGS_PAGES: &'static [&'static str] = &["connection", "zones"];
///
///     async fn discover(&self, search: &Search) -> Result<Vec<Candidate<Receiver>>, SetupError> {
///         let found = match search.address() {
///             // An error of invalid input shows the search page again with the message.
///             Some(address) => vec![probe(address)
///                 .await
///                 .ok_or_else(|| SetupError::invalid_input("No receiver at this address."))?],
///             None => scan(search.discovery()).await,
///         };
///         let candidate = |r: Receiver| Candidate::new(r.id.clone(), r.name.clone(), r);
///         Ok(found.into_iter().map(candidate).collect())
///     }
///
///     async fn pair(&self, _ui: &mut SetupUi, receiver: Receiver) -> Result<Receiver, SetupError> {
///         // No pairing: the receiver is set up at once.
///         Ok(receiver)
///     }
///
///     fn settings_form(&self, page: &str, receiver: &Receiver, _ctx: &SettingsContext) -> Option<Form> {
///         match page {
///             "connection" => {
///                 let step = Field::number("volume_step", "Volume step", receiver.volume_step);
///                 Some(Form::new("Connection").field(step))
///             }
///             "zones" if receiver.zones > 1 => {
///                 let zones = Field::number("zones", "Zones", receiver.zones).min(1).max(3);
///                 Some(Form::new("Zones").field(zones))
///             }
///             _ => None,
///         }
///     }
///
///     async fn apply_settings(
///         &self,
///         page: &str,
///         mut receiver: Receiver,
///         input: &InputValues,
///     ) -> Result<Receiver, SetupError> {
///         // A value that cannot be parsed shows the same page again with the message.
///         match page {
///             "connection" => receiver.volume_step = input.parse("volume_step")?,
///             _ => receiver.zones = input.parse("zones")?,
///         }
///         Ok(receiver)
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

    /// The names of the settings pages, in the order they are shown. Each name is given to
    /// [`settings_form`](Self::settings_form) and [`apply_settings`](Self::apply_settings),
    /// and names the page in the log as `settings.<name>`. One page, `settings`, unless a
    /// driver needs more.
    const SETTINGS_PAGES: &'static [&'static str] = &["settings"];

    /// The devices the user can set up, for what the user entered on the search page: the
    /// device at the [address](Search::address), or without one the devices in the network
    /// (see [`Search::discovery`]). No page: the flow shows the choice.
    ///
    /// Nothing found, or an error of the kind
    /// [`InvalidInput`](super::SetupErrorKind::InvalidInput) for an address that is wrong,
    /// shows the search page again with the message. Without a search page the setup fails
    /// as not found then.
    ///
    /// Devices that are configured already may be among them: when the user adds a device to
    /// the configured ones, the flow leaves them out; a first setup and a reset offer them, to
    /// set the same device up again. A device found a second time, by its id, is left out
    /// with a warning.
    ///
    /// The call is dropped when the setup is aborted.
    fn discover(
        &self,
        search: &Search,
    ) -> impl Future<Output = Result<Vec<Candidate<Self::Found>>, SetupError>> + Send;

    /// A conversation: sets the device up that the user chose, asking the user what it takes
    /// through `ui`, and returns the device as it is stored. A device that needs no pairing is
    /// returned at once. The values of the search and the choice page are in
    /// [`SetupUi::answers`].
    ///
    /// In a first setup and a reset, the configured devices are replaced only after the last
    /// step, so the running driver is still connected to them meanwhile. A device that
    /// accepts one connection only, or that shows a PIN only to a new client, may need the
    /// driver to let go of it first. A device returned with the id of a configured one
    /// reaches the running driver as [`DeviceChange::Updated`](crate::config::DeviceChange::Updated)
    /// with the device as it was and as it is now. When the user adds a device, an id of a
    /// configured device is refused as already configured.
    ///
    /// The call is dropped when the setup is aborted: what has to end with it, such as a
    /// pairing mode of the device, belongs in a value that ends it when dropped.
    fn pair(
        &self,
        ui: &mut SetupUi,
        found: Self::Found,
    ) -> impl Future<Output = Result<Self::Device, SetupError>> + Send;

    /// A declared page: the form of the settings page `page` for the device, or `None` to
    /// skip the page. The device is as the earlier pages left it. `ctx` tells whether the
    /// device is new, after pairing, or configured from the menu, and whether the user chose
    /// the enhanced options ([`DeviceSetupFlow::with_expert_options`]): a page may have more
    /// fields then, or be shown only then.
    ///
    /// Without I/O: the flow also calls it to know whether the menu offers `configure`, which
    /// it does if a configured device has a form, with or without the enhanced options, and
    /// which devices the device page offers for it. The flow shows the page with the id
    /// `settings.<page>`.
    fn settings_form(
        &self,
        page: &str,
        device: &Self::Device,
        ctx: &SettingsContext,
    ) -> Option<Form> {
        let _ = (page, device, ctx);
        None
    }

    /// The values of the settings page `page`: returns the device with them. The next page is
    /// built from the device returned, and the flow stores it after the last page.
    ///
    /// An error of the kind [`InvalidInput`](super::SetupErrorKind::InvalidInput), also from
    /// [`InputValues::parse`], shows the same page again with the message; the Remote keeps
    /// the values the user entered. Any other error ends the setup.
    ///
    /// The device returned takes the place of the configured one, also with another id. An id
    /// of another configured device, or when the user adds a device of any configured device
    /// or of another device of the same setup, is refused as already configured. What the
    /// running driver stored for it while the user answered is kept only as far as
    /// [`merge`](Self::merge) keeps it.
    ///
    /// The call is dropped when the setup is aborted.
    fn apply_settings(
        &self,
        page: &str,
        device: Self::Device,
        input: &InputValues,
    ) -> impl Future<Output = Result<Self::Device, SetupError>> + Send {
        let _ = (page, input);
        async { Ok(device) }
    }

    /// The driver's own entries in the field `action` of the menu, after those of the library
    /// and before `log_level`. An id of the library (`add`, `configure`, `remove`, `reset`,
    /// `backup_restore`, `log_level`) is left out, with an error in the log.
    fn menu_actions(&self) -> Vec<MenuAction> {
        Vec::new()
    }

    /// A conversation: runs the own menu action with the id `action`, asking the user what it
    /// takes through `ui`. `device` is the device the user chose for an action made with
    /// [`MenuAction::for_device`], and `None` otherwise.
    ///
    /// A device returned is stored. For an action with a device, in its place; an id of
    /// another configured device is refused as already configured. For an action without a
    /// device, it is added or replaces the device with its id; with
    /// [`DeviceSetupFlow::single_device`] it replaces the one device. A device in the place of a
    /// stored one is stored through [`merge`](Self::merge). `None` changes nothing. The call is
    /// dropped when the setup is aborted.
    fn action(
        &self,
        ui: &mut SetupUi,
        action: &str,
        device: Option<Self::Device>,
    ) -> impl Future<Output = Result<Option<Self::Device>, SetupError>> + Send {
        let _ = (ui, action, device);
        async { Err(SetupError::not_supported()) }
    }

    /// The device to store in place of a stored device with its id: after the settings pages
    /// of a configured device, an own [`action`](Self::action), or the pairing of a device
    /// that is configured already, as in a reset.
    ///
    /// - `before`: the device as it was stored when the setup took its copy: when the user
    ///   chose the device on the device page, or else when the first pairing or the own action
    ///   started. With several devices paired in one setup, it is older than the pairing of
    ///   the later ones. `None` if the device was stored only after that.
    /// - `stored`: the device as it is stored now. What differs from `before` is what the
    ///   running driver stored meanwhile, such as an address it learned with
    ///   [`DeviceStore::update`](crate::config::DeviceStore::update).
    /// - `edited`: the device of the setup. What differs from `before` is what the user or
    ///   the pairing changed. After a pairing, `edited` is the device that
    ///   [`pair`](Self::pair) returned, not a copy of `before`: compare only the values that
    ///   `pair` and the settings pages set. A `pair` that reads the store itself has a later
    ///   copy than `before`.
    ///
    /// Keep the driver's changes where the setup did not change the same value, and keep the
    /// id of `edited`. Not called for a restored device, or one without a stored device of its
    /// id. Without I/O: it runs while the store is changed. Default: `edited`.
    ///
    /// ```
    /// # #[derive(Clone)] struct Tv { address: String }
    /// # fn merge(before: Option<&Tv>, stored: &Tv, edited: Tv) -> Tv {
    /// // The address the driver learned, unless the setup changed it as well.
    /// let changed_by_setup = before.is_some_and(|before| before.address != edited.address);
    /// match changed_by_setup {
    ///     true => edited,
    ///     false => Tv { address: stored.address.clone(), ..edited },
    /// }
    /// # }
    /// ```
    fn merge(
        &self,
        before: Option<&Self::Device>,
        stored: &Self::Device,
        edited: Self::Device,
    ) -> Self::Device {
        let _ = (before, stored);
        edited
    }
}

/// The setup flow of a driver with a list of devices, made from its [`DeviceSetup`]. Give
/// it to [`IntegrationBuilder::setup`](crate::IntegrationBuilder::setup).
///
/// - **A first setup** shows the search page, with an address that may stay empty; asks the
///   driver for the devices; lets the user choose one, unless there is one at the address
///   the user entered; has the driver pair it; shows the driver's settings pages for it; and
///   stores it in place of all devices stored before. When nothing is found, or the driver
///   rejects the address, the search page is shown again with the message.
/// - **A restore at a first setup**: the first page of the library has the choice
///   `setup_mode` ([`restore_field`](Self::restore_field)) between setting up a new device and
///   restoring a backup. A restore shows the backup page empty, and the pasted list becomes
///   the devices, without a search or a pairing. A driver with a first page of its own adds
///   the field to it to offer the restore.
/// - **A later setup** shows a menu of actions: add a device, configure or remove one, start
///   over as a first setup, back up and restore the devices, and the driver's own actions.
///   `configure` is selected, or `add` when no device can be configured. An action for a
///   device then asks for the device on the device page, which is skipped when there is one
///   device to choose from, except for a removal. A device that the driver pairs or configures with the id of
///   another configured device is refused as already configured. The backup is the list of
///   devices as JSON, in the form [`DeviceStore`] keeps them, shown in a text field to copy.
///   A list that is pasted back replaces all devices; a text that is not a list of devices,
///   or has an id twice, is refused and nothing changes.
///
/// The steps are named and logged at debug level with the id of their page: `menu`,
/// `device`, `search`, `discover`, `choice`, `pair`, `settings.<page>`, `action`, `backup`,
/// `log_level` and `store`.
///
/// The running driver learns of the result from the store, see
/// [`DeviceStore::changes`]. A setup that is aborted before its result is stored stores
/// nothing.
///
/// The texts of the pages come from the catalog of the library
/// ([`Catalog::library`]), in every language it has. Their keys start with
/// `setup.devices.`; [`with_texts`](Self::with_texts) changes single ones. The fields of the
/// pages have the ids that the setup flows of existing drivers use: `action` in the menu,
/// `device` on the device page, `address`, `choice` for the found devices, and `config` for
/// the backup.
///
/// ```no_run
/// use ucr_integration::config::DeviceStore;
/// use ucr_integration::setup::{DeviceSetup, DeviceSetupFlow, Field};
/// use ucr_integration::{DriverMetadata, Integration};
///
/// # async fn example<S: DeviceSetup>(
/// #     metadata: DriverMetadata, tv_setup: S,
/// # ) -> Result<(), Box<dyn std::error::Error>> {
/// let devices = DeviceStore::open("devices.json").await?;
/// let flow = DeviceSetupFlow::new(tv_setup, devices.clone())
///     .choice_field(Field::checkbox("volume", "Control the volume", true));
/// let integration = Integration::builder(metadata).setup(flow).bind().await?;
/// // Follow `devices.changes()` to add and remove the devices of the running driver.
/// # Ok(())
/// # }
/// ```
pub struct DeviceSetupFlow<S: DeviceSetup> {
    setup: S,
    devices: DeviceStore<S::Device>,
    texts: Catalog,
    /// The fields the driver adds to the search page and the choice page.
    search_fields: Vec<Field>,
    choice_fields: Vec<Field>,
    search_page: bool,
    select_many: bool,
    single_device: bool,
    expert_options: bool,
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

impl<S: DeviceSetup> DeviceSetupFlow<S> {
    /// The flow that sets devices up with `setup` and keeps them in `devices`.
    pub fn new(setup: S, devices: DeviceStore<S::Device>) -> Self {
        Self {
            setup,
            devices,
            texts: Catalog::library(),
            search_fields: Vec::new(),
            choice_fields: Vec::new(),
            search_page: true,
            select_many: false,
            single_device: false,
            expert_options: false,
            #[cfg(feature = "logging")]
            log: None,
        }
    }

    /// Adds a field to the search page, below the address. Its value is in
    /// [`Search::values`] and in [`SetupUi::answers`].
    #[must_use]
    pub fn search_field(mut self, field: impl Into<Field>) -> Self {
        self.search_fields.push(field.into());
        self
    }

    /// Sets the devices up without the search page: the driver searches the network for them
    /// at once, and the first page is the choice. When the driver finds nothing, the setup
    /// fails as not found.
    #[must_use]
    pub fn without_search_page(mut self) -> Self {
        self.search_page = false;
        self
    }

    /// Adds a field to the page where the user chooses the device, below the choice. Its value
    /// is in [`SetupUi::answers`] while the driver pairs the device. With such a field the
    /// page is also shown for the one device at an entered address.
    #[must_use]
    pub fn choice_field(mut self, field: impl Into<Field>) -> Self {
        self.choice_fields.push(field.into());
        self
    }

    /// Lets the user choose several of the found devices, with a checkbox per device. The
    /// devices are paired and configured one after the other and stored in one write; when
    /// one fails, none is stored. Without effect with [`single_device`](Self::single_device).
    #[must_use]
    pub fn select_many(mut self) -> Self {
        self.select_many = true;
        self
    }

    /// For a driver with one device, such as a hub, a server or an account: there is no
    /// device page, and the menu does not offer `add` or `remove`. `configure` and the own
    /// actions for a device get the one stored device, and a first setup replaces it. So does
    /// a device returned by an own action without a device. A backup with more than one device
    /// is refused.
    #[must_use]
    pub fn single_device(mut self) -> Self {
        self.single_device = true;
        self
    }

    /// Adds a checkbox `expert` for enhanced options, as many drivers have: on the first page of
    /// a first setup (the search page, or the choice page without one) and in the menu of a
    /// later setup. The chosen action runs as without it; the driver shows more where it
    /// wants: [`SettingsContext::expert`] in [`DeviceSetup::settings_form`],
    /// [`SetupUi::expert`] in the pairing and the own actions, [`Search::expert`] in
    /// [`DeviceSetup::discover`]. In the menu it counts for `add`, `configure`, `reset` and the
    /// own actions.
    #[must_use]
    pub fn with_expert_options(mut self) -> Self {
        self.expert_options = true;
        self
    }

    /// Offers the log level in the menu of a later setup: the action `log_level`, the last one,
    /// shows a page where the user can override the default log level, or set it back (see
    /// [`LogHandle::override_level`](crate::logging::LogHandle::override_level)).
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

    /// The choice between setting up a new device and restoring a backup, for the first page of
    /// a first setup. The first page of the library has it; a driver with a first page of its
    /// own ([`DriverMetadata::with_setup_form`](crate::DriverMetadata::with_setup_form)) adds
    /// it there to offer the restore. Its id is `setup_mode`, with the items `new`, selected,
    /// and `restore`. A first page in `setup_data_schema` of `driver.json`
    /// ([`DriverMetadata::from_json`](crate::DriverMetadata::from_json)) has this dropdown with
    /// the same id and items to offer it; without it, a first setup never restores.
    pub fn restore_field(&self) -> Field {
        let text = |key: &str| self.texts.text(&format!("setup.devices.first.{key}"));
        let items = [
            (runner::NEW, text("new")),
            (runner::RESTORE, text("restore")),
        ];
        Field::dropdown(runner::SETUP_MODE, text("label"), items)
            .selected(runner::NEW)
            .into()
    }

    /// Takes the texts of the pages from `texts` where it has their keys, and from the
    /// library otherwise. The keys are those of `locales/en_US.json` of the library under
    /// `setup.devices`: `setup.devices.address.note`, for example, is the note about the
    /// address, which a driver may want to word for its devices. [`SetupUi::text`] reads
    /// the driver's own keys from it.
    #[must_use]
    pub fn with_texts(mut self, texts: &Catalog) -> Self {
        self.texts = texts.over(&Catalog::library());
        self
    }
}

impl<S: DeviceSetup> SetupFlow for DeviceSetupFlow<S> {
    async fn run(&self, ctx: SetupContext) -> Result<(), SetupError> {
        runner::Run::new(self, ctx).run().await
    }

    fn first_page_fields(&self) -> Vec<Field> {
        vec![self.restore_field()]
    }
}
