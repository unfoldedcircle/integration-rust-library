//! The standard setup of a driver with a list of devices.
//!
//! - `frame`: the route through the named steps, a state machine;
//! - `runner`: does the work of each step and feeds the result to the frame;
//! - `ui`: what the driver gets: the search, the pages of a conversation, its menu actions.

mod frame;
mod runner;
mod ui;

use std::future::Future;

pub use self::ui::{MenuAction, Search, SearchContext, SettingsContext, SetupUi};
use super::{Field, Form, InputValues, SetupContext, SetupError, SetupFlow};
use crate::Text;
use crate::config::{DeviceConfig, DeviceStore};
use crate::i18n::Catalog;

/// The ids of the fields of the [`DeviceSetupFlow`], for `driver.json` and for tests that
/// answer its pages. Each starts with [`PREFIX`](field_ids::PREFIX), so it can't clash with a
/// field of the driver on the same page.
pub mod field_ids {
    /// The start of every id of a field of the library. A field of the driver whose id starts
    /// with it is left out of the pre-search page and the page of the choice, with an error in
    /// the log.
    pub const PREFIX: &str = "uc.";
    /// The checkbox of the intro page that chooses the advanced setup, see
    /// [`DeviceSetupFlow::advanced_field`](super::DeviceSetupFlow::advanced_field).
    pub const EXPERT: &str = "uc.expert";
    /// The action chosen in the menu, such as `add` or an own action.
    pub const ACTION: &str = "uc.action";
    /// The device of a menu action for one device.
    pub const DEVICE: &str = "uc.device";
    /// The choice of the advanced page: `search`, `address` or `restore`.
    pub const MODE: &str = "uc.mode";
    /// The address on the address page.
    pub const ADDRESS: &str = "uc.address";
    /// The device chosen of those found. Where several can be chosen, each has a checkbox with
    /// the id `uc.choice.<device id>`.
    pub const CHOICE: &str = "uc.choice";
    /// The text of the backup on the backup and the restore page.
    pub const CONFIG: &str = "uc.config";
    /// The level on the log level page.
    pub const LOG_LEVEL: &str = "uc.log_level";
    /// The note at the top of the address, the backup, the restore and the log level page.
    pub const INFO: &str = "uc.info";
}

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
/// Before the flow, the Remote shows the intro page of the driver metadata
/// (`setup_data_schema`). The flow has three kinds of page:
///
/// | Kind | Pages | Built by | Shown, shown again and aborted by |
/// |---|---|---|---|
/// | Library page | menu, device, advanced, address, not found, choice, backup, restore, log level | the library; the driver adds fields with [`choice_field`](DeviceSetupFlow::choice_field) | the library |
/// | Declared page | the pre-search page ([`search_form`](Self::search_form)) and the settings pages, named in [`SETTINGS_PAGES`](Self::SETTINGS_PAGES) | the driver: [`search_form`](Self::search_form), [`settings_form`](Self::settings_form) and [`apply_settings`](Self::apply_settings) | the library |
/// | Conversation | the pages of [`pair`](Self::pair) and [`action`](Self::action) | the driver, through [`SetupUi`] | the driver, through [`SetupUi`] |
///
/// [`discover`](Self::discover) shows no page: it finds the devices, in the network or at the
/// address the user entered in the advanced setup. [`menu_actions`](Self::menu_actions) adds the driver's own entries to the menu.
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
///             // An error of invalid input shows the address page again with the message.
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

    /// A declared page before the search: the form with what the search or the lookup at an
    /// address needs, such as an account, or `None` for no page, the default. Its values are
    /// in [`Search::values`] and [`SetupUi::answers`]. On the address page of the advanced
    /// setup its fields follow the address. The flow shows the page with the id `search`.
    ///
    /// The ids of the library's fields start with `uc.` ([`field_ids`]), so a field such as
    /// `address` or `info` is the driver's own: its value is in [`Search::values`], and
    /// [`Search::address`] stays `None` on the normal path. A field whose id starts with `uc.`
    /// is left out. On the address page, [`SearchContext::address_page`] is `true`: leave out
    /// a field there that duplicates the library's address.
    ///
    /// Without I/O.
    fn search_form(&self, ctx: &SearchContext) -> Option<Form> {
        let _ = ctx;
        None
    }

    /// The devices the user can set up: the devices in the network (see
    /// [`Search::discovery`]), or in the advanced setup the device at the
    /// [address](Search::address) the user entered. No page: the flow shows the choice.
    ///
    /// Nothing found, or an error of the kind
    /// [`InvalidInput`](super::SetupErrorKind::InvalidInput) for values that are wrong, shows
    /// the pre-search page again with the message, or the address page on the address path.
    /// Without a pre-search page, a page says that nothing was found and how to make the
    /// device findable, with the message of the error if there is one; it searches again when
    /// the user continues.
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
    /// returned at once. The values of the pages before are in [`SetupUi::answers`].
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
    /// the advanced setup ([`DeviceSetupFlow::advanced_field`]): a page may have more fields
    /// then, or be shown only then.
    ///
    /// Without I/O: the flow also calls it to know whether the menu offers `configure`, which
    /// it does if a configured device has a form, and which devices the device page offers for
    /// it. The flow shows the page with the id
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

    /// Marks a configured device that needs the user, with the reason: a TV that rejected the
    /// pairing and has to be paired again, for example. `None` for a device that is fine, the
    /// default.
    ///
    /// The device page lists a marked device as `! <name> (<id>): <reason>`, in each language
    /// of the reason, and preselects the first marked device for an own
    /// [action for a device](MenuAction::for_device), such as "pair again". It reads what the
    /// driver knows while it runs as well as the stored device. Without I/O: it is called
    /// while the page is built.
    fn attention(&self, device: &Self::Device) -> Option<Text> {
        let _ = device;
        None
    }

    /// The driver's own entries in the field [`field_ids::ACTION`] of the menu, after those of the library
    /// and before `log_level`. One made with [`MenuAction::advanced`] is offered only in the
    /// advanced setup. An id of the library (`add`, `configure`, `remove`, `reset`, `backup`,
    /// `restore`, `log_level`) is left out, with an error in the log.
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

    /// Checks the devices of a backup before they replace the configured devices, for what the
    /// library cannot know: a credential that does not load, or a value outside the range the
    /// driver accepts. Called after the library's own checks (a list of devices, ids not empty
    /// and given once) and only if the backup differs from the configured devices.
    ///
    /// An error of the kind [`InvalidInput`](super::SetupErrorKind::InvalidInput) shows the
    /// restore page again with the message and the pasted text, and nothing is replaced. Name
    /// the device and the problem, never a value: a backup can hold credentials. Any other
    /// error ends the setup. Default: every backup is accepted.
    ///
    /// The call is dropped when the setup is aborted.
    fn check_restore(
        &self,
        devices: &[Self::Device],
    ) -> impl Future<Output = Result<(), SetupError>> + Send {
        let _ = devices;
        async { Ok(()) }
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
/// The Remote shows the intro page of the driver metadata (`setup_data_schema`) at every setup,
/// before the flow. It should only inform: what the driver does and what the user needs. Its
/// one field for the flow is the checkbox [`advanced_field`](Self::advanced_field), `uc.expert`:
/// the advanced setup.
///
/// - **A first setup** shows the driver's pre-search page if it has one
///   ([`DeviceSetup::search_form`]), asks the driver for the devices in the network, lets the
///   user choose one, has the driver pair it, shows the driver's settings pages for it, and
///   stores it in place of all devices stored before. When nothing is found, a page says how
///   to make the device findable and searches again when the user continues; with a
///   pre-search page, that page is shown again with the message.
/// - **The advanced setup** starts with a page that offers to search the network, to enter
///   the address of the device ([`without_address_entry`](Self::without_address_entry) leaves
///   it out), or, in a first setup and a reset, to restore a backup. The driver's
///   [settings pages](SettingsContext::expert), pairing and actions may show more.
/// - **A later setup** shows a menu of actions: configure, add or remove a device, start over
///   as a first setup, and the driver's own actions; the advanced setup adds backup, restore,
///   the log level and the driver's advanced actions. `configure` is selected, or `add` when no
///   device can be configured. An action for a device asks for the device on the device page,
///   which is skipped when there is one device to choose from, except for a removal. A device
///   that the driver pairs or configures with the id of another configured device is refused
///   as already configured. The backup is the list of devices as JSON, in the form
///   [`DeviceStore`] keeps them, shown in a text field to copy; it changes nothing. A list
///   pasted on the restore page replaces all devices; a text that is not a list of devices, or
///   has an id twice, is refused and nothing changes.
///
/// The steps are named and logged at debug level with the id of their page: `menu`,
/// `device`, `advanced`, `search`, `address`, `discover`, `not_found`, `choice`, `pair`,
/// `settings.<page>`, `action`, `backup`, `restore`, `log_level` and `store`.
///
/// The running driver learns of the result from the store, see
/// [`DeviceStore::changes`]. A setup that is aborted before its result is stored stores
/// nothing.
///
/// The texts of the pages come from the catalog of the library
/// ([`Catalog::library`]), in every language it has. Their keys start with
/// `setup.devices.`; [`with_texts`](Self::with_texts) changes single ones. The fields of the
/// pages have the ids of [`field_ids`], which start with `uc.`: `uc.action` in the menu,
/// `uc.device` on the device page, `uc.mode` on the advanced page, `uc.address`, `uc.choice` for
/// the found devices, `uc.config` for the backup and the restore, and `uc.info` for the note
/// at the top of a page.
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
    /// The fields the driver adds to the choice page.
    choice_fields: Vec<Field>,
    /// Whether the advanced setup offers to enter the address of a device.
    address_entry: bool,
    select_many: bool,
    single_device: bool,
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
            choice_fields: Vec::new(),
            address_entry: true,
            select_many: false,
            single_device: false,
            #[cfg(feature = "logging")]
            log: None,
        }
    }

    /// For a driver that cannot look a device up by its address, such as one whose devices are
    /// found through an account: the advanced setup does not offer to enter the address.
    #[must_use]
    pub fn without_address_entry(mut self) -> Self {
        self.address_entry = false;
        self
    }

    /// Adds a field to the page where the user chooses the device, below the choice. Its value
    /// is in [`SetupUi::answers`] while the driver pairs the device. With such a field the
    /// page is also shown for the one device at an entered address. Ids that start with `uc.`
    /// ([`field_ids::PREFIX`]) are the library's: a field with one is left out, with an error
    /// in the log.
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
    /// a device returned by an own action without a device. A restore with more than one device
    /// is refused.
    #[must_use]
    pub fn single_device(mut self) -> Self {
        self.single_device = true;
        self
    }

    /// Offers the log level in the menu of an advanced later setup: the action `log_level`, the
    /// last one,
    /// shows a page where the user can override the default log level, or set it back (see
    /// [`LogHandle::override_field`](crate::logging::LogHandle::override_field)). With
    /// [`LogHandle::with_driver_targets`](crate::logging::LogHandle::with_driver_targets), the
    /// page also offers debug and trace for the driver only. A value the page did not offer
    /// shows it again with an error.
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

    /// The checkbox for the intro page that chooses the advanced setup: the address of a
    /// device, restoring a backup, the backup, the log level, the driver's advanced menu
    /// actions, and what the driver shows more where [`SettingsContext::expert`],
    /// [`SetupUi::expert`] or [`Search::expert`] is `true`. Its id is
    /// [`field_ids::EXPERT`], `uc.expert`, unticked.
    ///
    /// The Remote reads the intro page from `setup_data_schema` of `driver.json` when the
    /// driver is installed: put the checkbox there, as the setup guide shows. This field is the
    /// same checkbox for [`DriverMetadata::with_setup_form`](crate::DriverMetadata::with_setup_form),
    /// with its label in every language of the library. Without the checkbox there is no
    /// advanced setup, and binding logs a warning that names the missing field.
    pub fn advanced_field(&self) -> Field {
        let label = self.texts.text("setup.devices.advanced.label");
        Field::checkbox(field_ids::EXPERT, label, false)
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

    fn intro_fields(&self) -> Vec<String> {
        vec![field_ids::EXPERT.to_owned()]
    }
}
