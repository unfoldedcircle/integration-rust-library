//! The runner of the standard flow: does the work of the step the frame is in, turns the
//! result into an event and feeds it to the frame. An error ends the setup in any step and is
//! no event.

use std::collections::{HashSet, VecDeque};
use std::future::Future;

use rust_fsm::StateMachine;
use tracing::{debug, error, warn};

use super::frame::{Event, Frame, MenuChoice, Output, Step};
use super::ui::{Search, SetupUi, merged};
use super::{Candidate, DeviceSetup, DeviceSetupFlow, MenuAction, SettingsContext};
use crate::Text;
use crate::config::DeviceConfig;
use crate::i18n::Args;
use crate::setup::{
    AbortSignal, Field, Form, InputValues, SetupContext, SetupError, SetupErrorKind,
};

/// The actions of the library in the menu.
const ADD: &str = "add";
const CONFIGURE: &str = "configure";
const REMOVE: &str = "remove";
const RESET: &str = "reset";
const BACKUP_RESTORE: &str = "backup_restore";
/// The action of the log level, and the field of the log level on its page.
const LOG_LEVEL: &str = "log_level";
const LIBRARY_ACTIONS: [&str; 6] = [ADD, CONFIGURE, REMOVE, RESET, BACKUP_RESTORE, LOG_LEVEL];
/// The fields of the library pages.
const ACTION: &str = "action";
const ADDRESS: &str = "address";
const CHOICE: &str = "choice";
const CONFIG: &str = "config";
const DEVICE: &str = "device";
/// The checkbox of the enhanced options.
const EXPERT: &str = "expert";
/// The choice of the first page between a new device and a restore, and its items.
pub(super) const SETUP_MODE: &str = "setup_mode";
pub(super) const NEW: &str = "new";
pub(super) const RESTORE: &str = "restore";

/// What the store does with the devices that were paired and configured.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Mode {
    /// A first setup or a reset: they replace all devices.
    Replace,
    /// They are added to the configured devices.
    Add,
    /// The device takes the place of the configured device with this id.
    Configure(String),
}

/// An action of the menu for a configured device, until the device is chosen.
enum DeviceAction {
    Configure,
    Remove,
    Own(MenuAction),
}

/// A change of the devices for the store.
enum Change<D> {
    /// All devices, from a backup.
    Replace(Vec<D>),
    /// All devices, paired: one with the id of a stored device is merged with it.
    ReplacePaired(Vec<D>),
    /// Devices added to the configured ones.
    Add(Vec<D>),
    /// A device in the place of the one with the id, or added without one.
    Put { id: Option<String>, device: D },
    /// The device with the id goes.
    Remove(String),
}

/// One setup of the standard flow.
pub(super) struct Run<'f, S: DeviceSetup> {
    flow: &'f DeviceSetupFlow<S>,
    /// The setup, lent to the driver in a conversation.
    ui: SetupUi,
    frame: StateMachine<Frame>,
    /// The message to show the next page with: the page was rejected.
    rejected: Option<Text>,
    /// Whether the user chose the enhanced options.
    expert: bool,
    mode: Mode,
    /// What the user entered on the search page.
    search: Search,
    /// The devices `discover` found.
    candidates: Vec<Candidate<S::Found>>,
    /// The chosen devices that are not paired yet.
    chosen: VecDeque<Candidate<S::Found>>,
    /// The values of the search and the choice page.
    answers: InputValues,
    /// The device on the settings pages, and the form of the page.
    device: Option<S::Device>,
    form: Option<Form>,
    /// The devices that are paired and configured.
    done: Vec<S::Device>,
    /// A change other than a pairing: a removal, an action, a backup.
    change: Option<Change<S::Device>>,
    /// The action of the menu for a device, until the device is chosen.
    device_action: Option<DeviceAction>,
    /// The own action the user chose, with the chosen device.
    action: Option<(String, Option<S::Device>)>,
    /// The text of the backup page.
    backup: String,
    /// The devices as they were stored when the setup took its copy, for `merge`.
    before: Option<Vec<S::Device>>,
}

impl<'f, S: DeviceSetup> Run<'f, S> {
    pub(super) fn new(flow: &'f DeviceSetupFlow<S>, ctx: SetupContext) -> Self {
        let search = Search::new(&ctx, InputValues::default(), false);
        Self {
            flow,
            ui: SetupUi::new(ctx, flow.texts.clone()),
            frame: StateMachine::new(),
            rejected: None,
            expert: false,
            mode: Mode::Replace,
            search,
            candidates: Vec::new(),
            chosen: VecDeque::new(),
            answers: InputValues::default(),
            device: None,
            form: None,
            done: Vec::new(),
            change: None,
            device_action: None,
            action: None,
            backup: String::new(),
            before: None,
        }
    }

    /// Runs the setup from its start to its result.
    pub(super) async fn run(mut self) -> Result<(), SetupError> {
        let configured = self.ui.ctx.reconfigure();
        let restore = self.ui.ctx.values().get(SETUP_MODE) == Some(RESTORE);
        let mut event = match (configured, restore) {
            (false, true) => Event::Chose(MenuChoice::Backup),
            _ => Event::Begin { configured },
        };
        loop {
            event = match self.feed(event)? {
                Step::Start => return Err(self.bug("the setup is at its start again")),
                Step::Menu => self.menu().await?,
                Step::Device => self.device().await?,
                Step::Search => self.search().await?,
                Step::Discover => self.discover().await?,
                Step::Choice => self.choice().await?,
                Step::Pair => self.pair().await?,
                Step::Settings(index) => self.settings(index).await?,
                Step::Action => self.action().await?,
                Step::Backup => self.backup().await?,
                #[cfg(feature = "logging")]
                Step::LogLevel => self.log_level().await?,
                #[cfg(not(feature = "logging"))]
                Step::LogLevel => return Err(self.bug("a log level without a log output")),
                Step::Store => self.store().await?,
                Step::Done => return Ok(()),
            };
        }
    }

    /// Feeds the event to the frame and returns the step it is in then.
    fn feed(&mut self, event: Event) -> Result<Step, SetupError> {
        let from = *self.frame.state();
        let Ok(Some(output)) = self.frame.consume(&event) else {
            error!(
                setup = self.ui.ctx.setup,
                step = from.name(),
                ?event,
                "the standard setup flow refused an event"
            );
            return Err(self.unexpected());
        };
        let step = *self.frame.state();
        let page = Self::page_id(step);
        let (setup, name) = (self.ui.ctx.setup, step.name());
        match output {
            Output::Enter(_) => debug!(setup, step = name, page, "enters a setup step"),
            Output::Reshow => debug!(setup, step = name, page, "shows the setup page again"),
        }
        Ok(step)
    }

    /// The id of the page of a step.
    fn page_id(step: Step) -> Option<String> {
        match step {
            Step::Menu
            | Step::Device
            | Step::Search
            | Step::Choice
            | Step::Backup
            | Step::LogLevel => Some(step.name().to_owned()),
            Step::Settings(index) => S::SETTINGS_PAGES.get(index).map(|page| settings_id(page)),
            _ => None,
        }
    }

    /// A text of the pages, by its key below `setup.devices`.
    fn text(&self, key: &str) -> Text {
        self.flow.texts.text(&format!("setup.devices.{key}"))
    }

    /// The error of a setup that failed unexpectedly.
    fn unexpected(&self) -> SetupError {
        SetupError::other(self.flow.texts.text("setup.error.unexpected"))
    }

    /// A bug of the library: logged, and the setup fails.
    fn bug(&self, problem: &str) -> SetupError {
        error!(
            setup = self.ui.ctx.setup,
            problem, "the standard setup flow is in a state it should not be"
        );
        self.unexpected()
    }

    /// Shows a library or declared page, again with the message if it was rejected.
    async fn show(&mut self, form: Form) -> Result<InputValues, SetupError> {
        match self.rejected.take() {
            Some(message) => self.ui.ctx.ask_again(form, message).await,
            None => self.ui.ctx.ask(form).await,
        }
    }

    /// The menu of a later setup: the actions only. An action for a device chooses the device
    /// on the device page.
    async fn menu(&mut self) -> Result<Event, SetupError> {
        let flow = self.flow;
        let single = flow.single_device;
        let devices = flow.devices.all();
        let configured = !devices.is_empty();
        // With or without the enhanced options: the user chooses them on this page.
        let configurable = devices.iter().any(|device| {
            self.configurable(device, false)
                || flow.expert_options && self.configurable(device, true)
        });
        let library = [
            (CONFIGURE, configurable),
            (ADD, !single),
            (REMOVE, configured && !single),
            (RESET, configured || single),
            (BACKUP_RESTORE, true),
        ];
        let offered = |id: &str| library.iter().any(|(action, on)| *action == id && *on);
        let mut actions: Vec<(String, Text)> = library
            .iter()
            .filter(|(_, offered)| *offered)
            .map(|(id, _)| ((*id).to_owned(), self.text(&format!("menu.{id}"))))
            .collect();
        let own = own_actions(flow.setup.menu_actions(), configured);
        actions.extend(own.iter().map(|a| (a.id.clone(), a.label.clone())));
        #[cfg(feature = "logging")]
        if flow.log.is_some() {
            actions.push((LOG_LEVEL.to_owned(), self.text("menu.log_level")));
        }
        // Configure if a device has settings, else add a device, or set up the one device
        // again.
        let default = match (configurable, single) {
            (true, _) => CONFIGURE,
            (false, false) => ADD,
            (false, true) => RESET,
        };

        let action = Field::dropdown(ACTION, self.text("menu.action"), actions).selected(default);
        let form = Form::new(self.text("menu.title"))
            .id(Step::Menu.name())
            .field(action);
        let form = self.with_expert_checkbox(form);
        let input = self.show(form).await?;
        self.expert = flow.expert_options && input.checked(EXPERT);

        let choice = match input.text(ACTION)? {
            ADD if offered(ADD) => {
                self.mode = Mode::Add;
                MenuChoice::Add
            }
            RESET if offered(RESET) => {
                self.mode = Mode::Replace;
                MenuChoice::Reset
            }
            BACKUP_RESTORE => {
                self.backup = self.backup_text()?;
                MenuChoice::Backup
            }
            REMOVE if offered(REMOVE) => {
                self.device_action = Some(DeviceAction::Remove);
                MenuChoice::Device
            }
            CONFIGURE if offered(CONFIGURE) => {
                // Only with the enhanced options there is something to configure.
                if !devices.iter().any(|d| self.configurable(d, self.expert)) {
                    self.rejected = Some(self.text("error.only_enhanced"));
                    return Ok(Event::Rejected);
                }
                self.device_action = Some(DeviceAction::Configure);
                MenuChoice::Device
            }
            #[cfg(feature = "logging")]
            LOG_LEVEL if flow.log.is_some() => MenuChoice::LogLevel,
            id => {
                let Some(action) = own.into_iter().find(|action| action.id == id) else {
                    return Err(SetupError::invalid_input(self.text("error.not_in_list")));
                };
                if action.for_device {
                    self.device_action = Some(DeviceAction::Own(action));
                    MenuChoice::Device
                } else {
                    self.action = Some((action.id, None));
                    MenuChoice::Action
                }
            }
        };
        Ok(Event::Chose(choice))
    }

    /// The device for the action of the menu: a page with the configured devices, those with
    /// settings to configure, or none if there is one.
    async fn device(&mut self) -> Result<Event, SetupError> {
        let flow = self.flow;
        let Some(action) = self.device_action.take() else {
            return Err(self.bug("no action for a device"));
        };
        let mut devices = flow.devices.all();
        // The copy the setup works on, for `merge`.
        self.before = Some(devices.clone());
        if matches!(action, DeviceAction::Configure) {
            devices.retain(|device| self.configurable(device, self.expert));
        }
        // A removal is confirmed on the page, also with one device.
        let remove = matches!(action, DeviceAction::Remove);
        let device = match devices.len() {
            0 => return Err(self.bug("no device for the action of the menu")),
            1 if !remove => devices.remove(0),
            _ => {
                let title = match &action {
                    DeviceAction::Configure => self.text("menu.configure"),
                    DeviceAction::Remove => self.text("menu.remove"),
                    DeviceAction::Own(action) => action.label.clone(),
                };
                let items = devices.iter().map(|d| {
                    let label = format!("{} ({})", d.name(), d.id());
                    (d.id().to_owned(), label)
                });
                let choice = Field::dropdown(DEVICE, self.text("menu.devices"), items);
                let form = Form::new(title).id(Step::Device.name()).field(choice);
                let input = self.show(form).await?;
                let id = input.text(DEVICE)?;
                let Some(index) = devices.iter().position(|device| device.id() == id) else {
                    return Err(SetupError::invalid_input(self.text("error.not_in_list")));
                };
                devices.swap_remove(index)
            }
        };

        let choice = match action {
            DeviceAction::Configure => {
                let ctx = SettingsContext::new(false, self.expert);
                let Some((index, form)) = first_form(&flow.setup, &device, 0, &ctx) else {
                    return Err(self.bug("a device to configure without settings"));
                };
                self.mode = Mode::Configure(device.id().to_owned());
                self.device = Some(device);
                self.form = Some(form);
                MenuChoice::Configure(index)
            }
            DeviceAction::Remove => {
                self.change = Some(Change::Remove(device.id().to_owned()));
                MenuChoice::Remove
            }
            DeviceAction::Own(action) => {
                self.action = Some((action.id, Some(device)));
                MenuChoice::Action
            }
        };
        Ok(Event::Chose(choice))
    }

    /// Whether a settings page has a form for the configured device, with or without the
    /// enhanced options.
    fn configurable(&self, device: &S::Device, expert: bool) -> bool {
        let ctx = SettingsContext::new(false, expert);
        first_form(&self.flow.setup, device, 0, &ctx).is_some()
    }

    /// The form with the checkbox of the enhanced options, if the flow has them.
    fn with_expert_checkbox(&self, form: Form) -> Form {
        match self.flow.expert_options {
            true => form.field(Field::checkbox(EXPERT, self.text("expert.options"), false)),
            false => form,
        }
    }

    /// The first page of a first setup with the checkbox of the enhanced options; in a later
    /// setup the menu has it.
    fn with_first_expert_checkbox(&self, form: Form) -> Form {
        match self.ui.ctx.reconfigure() {
            true => form,
            false => self.with_expert_checkbox(form),
        }
    }

    /// The choice of the enhanced options on the first page of a first setup.
    fn take_first_expert(&mut self, input: &InputValues) {
        if !self.ui.ctx.reconfigure() {
            self.expert = self.flow.expert_options && input.checked(EXPERT);
        }
    }

    /// The search page, or none.
    async fn search(&mut self) -> Result<Event, SetupError> {
        let flow = self.flow;
        let values = if flow.search_page {
            let info = Field::label(
                "info",
                self.text("address.search"),
                self.text("address.note"),
            );
            let address = Field::text(ADDRESS, self.text("address.label"));
            let mut form = Form::new(self.text("address.title"))
                .id(Step::Search.name())
                .field(info)
                .field(address);
            for field in &flow.search_fields {
                form = form.field(field.clone());
            }
            let form = self.with_first_expert_checkbox(form);
            let input = self.show(form).await?;
            self.take_first_expert(&input);
            input
        } else {
            InputValues::default()
        };
        self.search = Search::new(&self.ui.ctx, values, self.expert);
        Ok(Event::Searched)
    }

    /// Asks the driver for the devices. Nothing found, or an address it rejects, is the
    /// search page again.
    async fn discover(&mut self) -> Result<Event, SetupError> {
        let flow = self.flow;
        let abort = self.ui.ctx.abort_signal();
        let found = unless_aborted(&abort, flow.setup.discover(&self.search)).await;
        let message = match found {
            Ok(mut candidates) if !candidates.is_empty() => {
                let mut ids = HashSet::new();
                candidates.retain(|candidate| {
                    let first = ids.insert(candidate.id.clone());
                    if !first {
                        warn!(
                            id = candidate.id,
                            "a second found device with the same id is left out"
                        );
                    }
                    first
                });
                if self.mode == Mode::Add {
                    let mut configured = Vec::new();
                    candidates.retain(|candidate| match flow.devices.matching(&candidate.id) {
                        Some(device) => {
                            configured.push(device);
                            false
                        }
                        None => true,
                    });
                    if candidates.is_empty() {
                        return Err(match configured.as_slice() {
                            [device] => self.configured_as(device),
                            _ => SetupError::already_configured(),
                        });
                    }
                }
                self.candidates = candidates;
                return Ok(Event::Found);
            }
            Ok(_) => self.text("error.none_found"),
            Err(error) if error.kind() == SetupErrorKind::InvalidInput => {
                let message = error.message().cloned();
                message.unwrap_or_else(|| self.text("error.none_found"))
            }
            Err(error) => return Err(error),
        };
        // Without a search page there is nothing the user could correct.
        if !flow.search_page {
            return Err(SetupError::not_found(message));
        }
        self.rejected = Some(message);
        Ok(Event::SearchAgain)
    }

    /// The choice of the found devices, or none for the one device at an entered address.
    async fn choice(&mut self) -> Result<Event, SetupError> {
        let flow = self.flow;
        let many = flow.select_many && !flow.single_device;
        let at_address = self.search.address().is_some() && self.candidates.len() == 1;
        if at_address && flow.choice_fields.is_empty() {
            self.chosen = self.candidates.drain(..).collect();
            self.answers = self.search.values().clone();
            return Ok(Event::Chosen);
        }

        let mut form = Form::new(self.text("choice.title")).id(Step::Choice.name());
        if many {
            for candidate in &self.candidates {
                let checkbox =
                    Field::checkbox(checkbox_id(&candidate.id), candidate.label.clone(), false);
                form = form.field(checkbox);
            }
        } else {
            let items = self
                .candidates
                .iter()
                .map(|c| (c.id.clone(), c.label.clone()));
            form = form.field(Field::dropdown(CHOICE, self.text("choice.label"), items));
        }
        for field in &flow.choice_fields {
            form = form.field(field.clone());
        }
        // Without a search page, the first page of a first setup.
        if !flow.search_page {
            form = self.with_first_expert_checkbox(form);
        }
        let input = self.show(form).await?;
        if !flow.search_page {
            self.take_first_expert(&input);
        }

        let chosen: Vec<bool> = if many {
            let checked = |c: &Candidate<S::Found>| input.checked(&checkbox_id(&c.id));
            self.candidates.iter().map(checked).collect()
        } else {
            let id = input.text(CHOICE)?;
            let chosen: Vec<bool> = self.candidates.iter().map(|c| c.id == id).collect();
            if !chosen.contains(&true) {
                return Err(SetupError::invalid_input(self.text("error.not_in_list")));
            }
            chosen
        };
        if !chosen.contains(&true) {
            self.rejected = Some(self.text("error.none_chosen"));
            return Ok(Event::Rejected);
        }
        let candidates = std::mem::take(&mut self.candidates).into_iter().zip(chosen);
        self.chosen = candidates
            .filter(|(_, chosen)| *chosen)
            .map(|(c, _)| c)
            .collect();
        self.answers = merged(self.search.values(), &input);
        Ok(Event::Chosen)
    }

    /// The driver pairs the next chosen device.
    async fn pair(&mut self) -> Result<Event, SetupError> {
        let flow = self.flow;
        let Some(Candidate { found, .. }) = self.chosen.pop_front() else {
            return Err(self.bug("no device to pair"));
        };
        // The devices before the first pairing, for `merge`.
        if self.before.is_none() {
            self.before = Some(flow.devices.all());
        }
        self.ui.start(self.answers.clone(), self.expert);
        let abort = self.ui.ctx.abort_signal();
        let device = unless_aborted(&abort, flow.setup.pair(&mut self.ui, found)).await?;
        // Before its settings pages, so the user does not fill them in for nothing.
        self.check_id(&device)?;
        self.next(device, 0)
    }

    /// Refuses a device with the id of another device: of a device paired before in this
    /// setup, or of a configured device when the device is added or another one configured.
    /// When a device is added, a configured device that [matches](DeviceConfig::matches) the
    /// id is named in the error.
    fn check_id(&self, device: &S::Device) -> Result<(), SetupError> {
        let id = device.id();
        if let Mode::Add = self.mode
            && let Some(configured) = self.flow.devices.matching(id)
        {
            warn!(
                id,
                configured = configured.id(),
                "the device is configured already"
            );
            return Err(self.configured_as(&configured));
        }
        let configured = || self.flow.devices.contains(id);
        let taken = self.done.iter().any(|done| done.id() == id)
            || match &self.mode {
                Mode::Replace | Mode::Add => false,
                Mode::Configure(chosen) => chosen != id && configured(),
            };
        if taken {
            warn!(id, "a device of the setup has the id of another device");
            return Err(SetupError::already_configured());
        }
        Ok(())
    }

    /// The error for a device that is configured already, as the configured device.
    fn configured_as(&self, configured: &S::Device) -> SetupError {
        let message = self.flow.texts.format(
            "setup.devices.error.configured_as",
            &Args::new().with("name", configured.name()),
        );
        SetupError::new(SetupErrorKind::AlreadyConfigured, message)
    }

    /// The event after the device was paired or a settings page applied: the next settings
    /// page with a form, the next chosen device, or the store.
    fn next(&mut self, device: S::Device, from: usize) -> Result<Event, SetupError> {
        let is_new = !matches!(self.mode, Mode::Configure(_));
        let ctx = SettingsContext::new(is_new, self.expert);
        if let Some((index, form)) = first_form(&self.flow.setup, &device, from, &ctx) {
            self.device = Some(device);
            self.form = Some(form);
            return Ok(Event::Next(Some(index)));
        }
        // The settings pages may have changed the id.
        self.check_id(&device)?;
        self.done.push(device);
        Ok(match self.chosen.is_empty() {
            true => Event::Next(None),
            false => Event::NextDevice,
        })
    }

    /// A settings page of the driver.
    async fn settings(&mut self, index: usize) -> Result<Event, SetupError> {
        let flow = self.flow;
        let page = S::SETTINGS_PAGES.get(index);
        let (Some(page), Some(form), Some(device)) = (page, self.form.clone(), self.device.clone())
        else {
            return Err(self.bug("a settings page without its form or device"));
        };
        let input = self.show(form).await?;
        let abort = self.ui.ctx.abort_signal();
        let applied = flow.setup.apply_settings(page, device, &input);
        match unless_aborted(&abort, applied).await {
            Ok(device) => self.next(device, index + 1),
            Err(error) if error.kind() == SetupErrorKind::InvalidInput => {
                let message = error.message().cloned();
                self.rejected = Some(message.unwrap_or_else(|| self.text("error.not_valid")));
                Ok(Event::Rejected)
            }
            Err(error) => Err(error),
        }
    }

    /// An own action of the driver.
    async fn action(&mut self) -> Result<Event, SetupError> {
        let flow = self.flow;
        let Some((action, device)) = self.action.take() else {
            return Err(self.bug("no action to run"));
        };
        let id = device.as_ref().map(|device| device.id().to_owned());
        // Without a device page, the devices before the action, for `merge`.
        if self.before.is_none() {
            self.before = Some(flow.devices.all());
        }
        let first_page = self.ui.ctx.values().clone();
        self.ui.start(first_page, self.expert);
        let abort = self.ui.ctx.abort_signal();
        let run = flow.setup.action(&mut self.ui, &action, device);
        let Some(device) = unless_aborted(&abort, run).await? else {
            return Ok(Event::Finished { changed: false });
        };
        self.change = Some(Change::Put { id, device });
        Ok(Event::Finished { changed: true })
    }

    /// The configured devices as the text of the backup page.
    fn backup_text(&self) -> Result<String, SetupError> {
        serde_json::to_string_pretty(&self.flow.devices.all()).map_err(|error| {
            error!(%error, "the devices of the driver cannot be written as JSON");
            self.unexpected()
        })
    }

    /// Shows the devices as JSON, to copy as a backup. A list that comes back changed
    /// replaces them; a text that is not a list of devices is refused on the same page.
    async fn backup(&mut self) -> Result<Event, SetupError> {
        // A restore at a first setup has no devices to show.
        let (title, note) = match self.ui.ctx.reconfigure() {
            true => ("backup.title", "backup.note"),
            false => ("restore.title", "restore.note"),
        };
        let info = Field::label("info", self.text(title), self.text(note));
        let config = Field::textarea(CONFIG, self.text("backup.config")).value(self.backup.clone());
        let form = Form::new(self.text(title))
            .id(Step::Backup.name())
            .field(info)
            .field(config);
        let input = self.show(form).await?;
        // The page is shown again with this text.
        self.backup = input.get(CONFIG).unwrap_or_default().to_owned();
        let error = match serde_json::from_str::<Vec<S::Device>>(&self.backup) {
            // The position only: the text holds credentials.
            Err(error) => self.flow.texts.format(
                "setup.devices.error.not_a_backup",
                &Args::new()
                    .with("line", error.line())
                    .with("column", error.column()),
            ),
            // Its entities could not be named.
            Ok(devices) if devices.iter().any(|d| d.id().is_empty()) => self.text("error.empty_id"),
            Ok(devices) if has_an_id_twice(&devices) => self.text("error.id_twice"),
            Ok(devices) if self.flow.single_device && devices.len() > 1 => {
                self.text("error.one_device")
            }
            Ok(devices) if devices == self.flow.devices.all() => {
                return Ok(Event::Finished { changed: false });
            }
            Ok(devices) => {
                self.change = Some(Change::Replace(devices));
                return Ok(Event::Finished { changed: true });
            }
        };
        self.rejected = Some(error);
        Ok(Event::Rejected)
    }

    /// The log level, to override the default level or to set it back.
    #[cfg(feature = "logging")]
    async fn log_level(&mut self) -> Result<Event, SetupError> {
        let flow = self.flow;
        let Some(log) = flow.log.as_ref() else {
            return Err(self.bug("a log level without a log output"));
        };
        let default = flow.texts.format(
            "setup.devices.log_level.default",
            &Args::new().with("level", log.default_level().to_string()),
        );
        let title = self.text("log_level.title");
        let level = log.override_field(LOG_LEVEL, title.clone(), default);
        let note = Field::label("info", title.clone(), self.text("log_level.note"));
        let form = Form::new(title)
            .id(Step::LogLevel.name())
            .field(note)
            .field(level);
        let input = self.show(form).await?;
        let level = crate::logging::parse_override(input.text(LOG_LEVEL)?)
            .map_err(|_| SetupError::invalid_input(self.text("error.not_in_list")))?;
        if self.ui.ctx.is_aborted() {
            return Err(SetupError::aborted());
        }
        log.override_level(level).await.map_err(|error| {
            error!(%error, "the log level cannot be stored");
            SetupError::other(self.text("error.not_stored"))
        })?;
        Ok(Event::Finished { changed: false })
    }

    /// Stores the devices, unless the setup was aborted meanwhile.
    async fn store(&mut self) -> Result<Event, SetupError> {
        let flow = self.flow;
        if self.ui.ctx.is_aborted() {
            return Err(SetupError::aborted());
        }
        let done = std::mem::take(&mut self.done);
        let change = match (self.change.take(), &self.mode) {
            (Some(change), _) => change,
            (None, Mode::Replace) => Change::ReplacePaired(done),
            (None, Mode::Add) => Change::Add(done),
            (None, Mode::Configure(id)) => match done.into_iter().next() {
                Some(device) => Change::Put {
                    id: Some(id.clone()),
                    device,
                },
                None => return Err(self.bug("no configured device to store")),
            },
        };
        // What the running driver stored meanwhile is in the stored device only.
        let before = self.before.take().unwrap_or_default();
        let merge = |stored: &S::Device, edited: S::Device| {
            let before = before.iter().find(|device| device.id() == stored.id());
            flow.setup.merge(before, stored, edited)
        };
        let stored = match change {
            Change::Replace(devices) => flow.devices.replace(devices).await,
            Change::ReplacePaired(devices) => flow.devices.replace_merged(devices, merge).await,
            Change::Add(devices) => flow.devices.add_all(devices, merge).await,
            Change::Put {
                id: Some(id),
                device,
            } => {
                if device.id() != id && flow.devices.contains(device.id()) {
                    warn!(
                        chosen = id,
                        returned = device.id(),
                        "the changed device has the id of another configured device"
                    );
                    return Err(SetupError::already_configured());
                }
                flow.devices.put(&id, device, false, merge).await
            }
            // Added, or in place of the device with its id; with `single_device` the one
            // device of the driver.
            Change::Put { id: None, device } => {
                let id = device.id().to_owned();
                let only = flow.single_device;
                flow.devices.put(&id, device, only, merge).await
            }
            Change::Remove(id) => flow.devices.remove(&id).await.map(|_| ()),
        };
        stored.map_err(|error| {
            error!(%error, "the devices of the driver cannot be stored");
            SetupError::other(self.text("error.not_stored"))
        })?;
        Ok(Event::Stored)
    }
}

/// The id of the page of a settings page.
fn settings_id(page: &str) -> String {
    format!("settings.{page}")
}

/// The id of the checkbox of a found device, with `select_many`.
fn checkbox_id(device: &str) -> String {
    format!("{CHOICE}.{device}")
}

/// The first settings page from the index `from` on that has a form for the device, with its
/// index.
fn first_form<S: DeviceSetup>(
    setup: &S,
    device: &S::Device,
    from: usize,
    ctx: &SettingsContext,
) -> Option<(usize, Form)> {
    let mut pages = S::SETTINGS_PAGES.iter().enumerate().skip(from);
    pages.find_map(|(index, page)| {
        let form = setup.settings_form(page, device, ctx)?;
        Some((index, form.id(settings_id(page))))
    })
}

/// The own actions of the driver that the menu offers: without those with an id of the
/// library, and without those for a device if none is configured.
fn own_actions(mut actions: Vec<MenuAction>, configured: bool) -> Vec<MenuAction> {
    actions.retain(|action| {
        if LIBRARY_ACTIONS.contains(&action.id.as_str()) {
            error!(
                action = action.id,
                "an own action of the setup menu has the id of an action of the library and is left out"
            );
            return false;
        }
        configured || !action.for_device
    });
    actions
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

#[cfg(test)]
mod tests {
    use serde::{Deserialize, Serialize};

    use std::sync::atomic::{AtomicU32, Ordering};

    use super::*;
    use crate::config::{ConfigStore, DeviceStore};
    use crate::setup::SetupUi;

    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    struct Lamp {
        id: String,
        zones: u8,
    }

    impl DeviceConfig for Lamp {
        fn id(&self) -> &str {
            &self.id
        }
        fn name(&self) -> &str {
            &self.id
        }
    }

    /// The page `zones` only for a lamp with zones; `new` only after pairing.
    struct LampSetup;

    impl DeviceSetup for LampSetup {
        type Device = Lamp;
        type Found = Lamp;
        const SETTINGS_PAGES: &'static [&'static str] = &["new", "general", "zones", "expert"];

        async fn discover(&self, _: &Search) -> Result<Vec<Candidate<Lamp>>, SetupError> {
            Ok(Vec::new())
        }

        async fn pair(&self, _: &mut SetupUi, lamp: Lamp) -> Result<Lamp, SetupError> {
            Ok(lamp)
        }

        fn settings_form(&self, page: &str, lamp: &Lamp, ctx: &SettingsContext) -> Option<Form> {
            match page {
                "new" if ctx.is_new() => Some(Form::new("New")),
                "expert" if ctx.expert() => Some(Form::new("Expert")),
                "general" => Some(Form::new("General")),
                "zones" if lamp.zones > 0 => Some(Form::new("Zones")),
                _ => None,
            }
        }
    }

    fn lamp(zones: u8) -> Lamp {
        Lamp {
            id: "1".into(),
            zones,
        }
    }

    #[test]
    fn the_first_settings_page_with_a_form() {
        let first = |lamp: &Lamp, from, is_new| {
            first_form(&LampSetup, lamp, from, &SettingsContext::new(is_new, false))
                .map(|(index, form)| (index, form.page_id().map(str::to_owned)))
        };
        assert_eq!(
            first(&lamp(0), 0, true),
            Some((0, Some("settings.new".into())))
        );
        assert_eq!(
            first(&lamp(0), 0, false),
            Some((1, Some("settings.general".into())))
        );
        assert_eq!(
            first(&lamp(2), 2, false),
            Some((2, Some("settings.zones".into())))
        );
        // A page without a form is skipped, and after the last there is none.
        assert_eq!(first(&lamp(0), 2, true), None);
        assert_eq!(first(&lamp(2), 3, true), None);
        // A page only with the enhanced options.
        let expert = first_form(&LampSetup, &lamp(0), 2, &SettingsContext::new(false, true));
        assert_eq!(expert.map(|(index, _)| index), Some(3));
    }

    #[test]
    fn own_actions_with_an_id_of_the_library_are_left_out() {
        let actions = || {
            vec![
                MenuAction::new("info", "Info"),
                MenuAction::new("reset", "Mine"),
                MenuAction::for_device("repair", "Pair again"),
                MenuAction::for_device("configure", "Mine"),
            ]
        };
        let ids = |actions: Vec<MenuAction>| -> Vec<String> {
            actions.into_iter().map(|action| action.id).collect()
        };
        assert_eq!(ids(own_actions(actions(), true)), ["info", "repair"]);
        // An action for a device needs a configured one.
        assert_eq!(ids(own_actions(actions(), false)), ["info"]);
    }

    /// A store in a directory of its own, removed at the end.
    struct TestStore(std::path::PathBuf, DeviceStore<Lamp>);

    impl TestStore {
        async fn new() -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let name = format!(
                "ucr-integration-runner-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            );
            let dir = std::env::temp_dir().join(name);
            let file = ConfigStore::at(dir.join("devices.json"));
            Self(dir, DeviceStore::with(file).await.unwrap())
        }
    }

    impl Drop for TestStore {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[tokio::test]
    async fn several_devices_are_stored_in_one_write() {
        let store = TestStore::new().await;
        let devices = &store.1;
        devices.add_or_update(lamp(0)).await.unwrap();
        let two = Lamp {
            id: "2".into(),
            zones: 0,
        };
        let three = Lamp {
            id: "3".into(),
            zones: 0,
        };
        for (mode, expected) in [
            (Mode::Add, vec![lamp(0), two.clone(), three.clone()]),
            (Mode::Replace, vec![two.clone(), three.clone()]),
        ] {
            let flow = DeviceSetupFlow::new(LampSetup, devices.clone()).select_many();
            let mut run = Run::new(&flow, SetupContext::for_test(false));
            run.mode = mode;
            run.done = vec![two.clone(), three.clone()];
            let writes = devices.writes();
            assert_eq!(run.store().await.unwrap(), Event::Stored);
            assert_eq!(devices.writes(), writes + 1);
            assert_eq!(devices.all(), expected);
        }
    }

    #[test]
    fn an_id_twice() {
        assert!(!has_an_id_twice(&[
            lamp(0),
            Lamp {
                id: "2".into(),
                zones: 0
            }
        ]));
        assert!(has_an_id_twice(&[lamp(0), lamp(1)]));
    }
}
