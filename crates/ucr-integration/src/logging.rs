//! Log output for a driver: readable in a terminal, with priorities in the systemd journal.
//!
//! The library logs through [`tracing`] and leaves the output to the driver. [`init`] is that
//! output for a driver that does not bring its own:
//!
//! ```no_run
//! # async fn example() {
//! let log = ucr_integration::logging::init();
//! tracing::info!("the driver starts");
//!
//! // Later, for example from an option of the setup:
//! log.set_level(ucr_integration::logging::Level::Debug);
//! # }
//! ```
//!
//! Records of libraries that use the `log` facade appear in the same output.
//!
//! `RUST_LOG` works as usual, for example `RUST_LOG=debug,mdns_sd=trace`: its default level is
//! the default level of the driver, and its levels per target apply in addition. A driver sets
//! a [`Filter`] in the same syntax while it runs, such as debug for its own code only:
//!
//! ```no_run
//! # fn example() -> Result<(), ucr_integration::logging::UnknownFilter> {
//! let log = ucr_integration::logging::init().with_driver_targets([env!("CARGO_CRATE_NAME")]);
//! log.set_filter(&"my_driver=debug".parse()?);
//! # Ok(())
//! # }
//! ```
//!
//! The mDNS crate `mdns_sd` logs at most at info, also when the driver logs at debug or trace:
//! below info it floods the output. `RUST_LOG` with a level for `mdns_sd` changes that.

use std::fmt;
use std::io::IsTerminal;
use std::path::PathBuf;
use std::str::FromStr;
use std::sync::{Arc, Mutex, PoisonError};

use tracing::level_filters::LevelFilter;
use tracing::{Event, Subscriber};
use tracing_subscriber::filter::{ParseError, Targets};
use tracing_subscriber::fmt::format::{Format, Writer};
use tracing_subscriber::fmt::{FmtContext, FormatEvent, FormatFields, MakeWriter};
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::registry::LookupSpan;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{Layer, Registry, reload};

use crate::Text;
use crate::config::{ConfigError, ConfigStore, config_dir};
use crate::setup::{DropdownField, Field};

/// The environment variable with the log level.
const LEVEL_VARIABLE: &str = "UC_LOG_LEVEL";
/// The usual environment variable with the log level and the levels per target.
const FILTER_VARIABLE: &str = "RUST_LOG";
/// The file in the configuration directory with the level the user chose.
const LEVEL_FILE: &str = "log_level.json";
/// Set by systemd for a service whose output goes to the journal.
const JOURNAL_VARIABLE: &str = "JOURNAL_STREAM";
/// Targets that flood the output below a level, with that level, unless `RUST_LOG` names them.
const QUIET_TARGETS: [(&str, Level); 1] = [("mdns_sd", Level::Info)];

/// How much is logged: the level and everything more severe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Level {
    /// Everything.
    Trace,
    /// Details for finding errors, including traced messages.
    Debug,
    /// What a driver normally reports: connections, setups, state changes.
    Info,
    /// What may need attention.
    Warn,
    /// Failures only.
    Error,
}

impl Level {
    fn filter(self) -> LevelFilter {
        match self {
            Self::Trace => LevelFilter::TRACE,
            Self::Debug => LevelFilter::DEBUG,
            Self::Info => LevelFilter::INFO,
            Self::Warn => LevelFilter::WARN,
            Self::Error => LevelFilter::ERROR,
        }
    }

    /// The level of a filter; `None` for `off`.
    fn of(filter: LevelFilter) -> Option<Self> {
        LEVELS.into_iter().find(|level| level.filter() == filter)
    }

    /// The name of the level, as in the environment variable `UC_LOG_LEVEL`.
    fn name(self) -> &'static str {
        match self {
            Self::Trace => "trace",
            Self::Debug => "debug",
            Self::Info => "info",
            Self::Warn => "warn",
            Self::Error => "error",
        }
    }
}

impl fmt::Display for Level {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// A text that is not the name of a [`Level`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("not a log level")]
pub struct UnknownLevel;

/// Reads the name of a level, in any case: `trace`, `debug`, `info`, `warn` (or `warning`)
/// and `error`.
impl FromStr for Level {
    type Err = UnknownLevel;

    fn from_str(name: &str) -> Result<Self, UnknownLevel> {
        match name.to_ascii_lowercase().as_str() {
            "trace" => Ok(Self::Trace),
            "debug" => Ok(Self::Debug),
            "info" => Ok(Self::Info),
            "warn" | "warning" => Ok(Self::Warn),
            "error" => Ok(Self::Error),
            _ => Err(UnknownLevel),
        }
    }
}

/// Log levels in the syntax of `RUST_LOG`: a default level and `target=level` entries,
/// separated by commas, such as `info,my_driver=debug`. A target applies to every record whose
/// target starts with its text: `my_driver` covers `my_driver::net`, and also the crate
/// `my_driver_utils`. The longest target that matches a record wins.
/// A target without a level, or with `off`, is allowed as in `RUST_LOG`; a word that is the
/// name of a level, in any case, is that level. Empty entries are left out. A [`Level`] is a
/// filter of only a default level.
///
/// ```
/// use ucr_integration::logging::{Filter, Level};
///
/// let filter: Filter = "my_driver=debug, info".parse()?;
/// assert_eq!(filter.level(), Some(Level::Info));
/// // Written with the default level first and the targets by name.
/// assert_eq!(filter.to_string(), "info,my_driver=debug");
/// # Ok::<(), ucr_integration::logging::UnknownFilter>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Filter {
    default: Option<LevelFilter>,
    /// By target name, each once.
    targets: Vec<(String, LevelFilter)>,
}

/// A text that is not a [`Filter`]: it has no entries, or an entry that is not a level or
/// `target=level`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("not a log filter")]
pub struct UnknownFilter;

impl FromStr for Filter {
    type Err = UnknownFilter;

    fn from_str(text: &str) -> Result<Self, UnknownFilter> {
        // A level as `Level` reads it, such as `WARNING`, which a level kept by hand may be.
        let entries = text.split(',').map(|entry| {
            let level = entry.trim().parse::<Level>();
            level.map_or_else(|_| entry.to_owned(), |level| level.name().to_owned())
        });
        let text = entries.collect::<Vec<_>>().join(",");
        match parse_filter(&text) {
            Some(Ok(targets)) => Ok(Self::of(&targets)),
            _ => Err(UnknownFilter),
        }
    }
}

impl fmt::Display for Filter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let default = self.default.iter().map(ToString::to_string);
        let targets = self.targets.iter();
        let targets = targets.map(|(target, level)| format!("{target}={level}"));
        let entries: Vec<String> = default.chain(targets).collect();
        f.write_str(&entries.join(","))
    }
}

impl From<Level> for Filter {
    fn from(level: Level) -> Self {
        Self {
            default: Some(level.filter()),
            targets: Vec::new(),
        }
    }
}

impl Filter {
    /// The default level of the filter, if it has one that is a [`Level`]: not for a filter of
    /// targets only, or for `off`.
    pub fn level(&self) -> Option<Level> {
        self.default.and_then(Level::of)
    }

    /// The filter of the levels that `targets` has.
    fn of(targets: &Targets) -> Self {
        let mut levels: Vec<(String, LevelFilter)> = targets
            .iter()
            .map(|(target, level)| (target.to_owned(), level))
            .collect();
        levels.sort_by(|a, b| a.0.cmp(&b.0));
        levels.dedup_by(|a, b| a.0 == b.0);
        Self {
            default: targets.default_level(),
            targets: levels,
        }
    }

    /// Whether the filter has no levels: no default level and no targets.
    fn is_empty(&self) -> bool {
        self.default.is_none() && self.targets.is_empty()
    }

    /// A filter of `level` for each of the targets, and no default level.
    fn for_targets(targets: &[String], level: Level) -> Self {
        let targets = targets
            .iter()
            .map(|target| (target.clone(), level.filter()));
        let mut filter = Self {
            default: None,
            targets: targets.collect(),
        };
        filter.targets.sort_by(|a, b| a.0.cmp(&b.0));
        filter.targets.dedup_by(|a, b| a.0 == b.0);
        filter
    }

    /// This filter with `over` laid over it: the default level of `over` if it has one, and
    /// the levels of the targets `over` names; the other targets keep their levels.
    fn merged(&self, over: &Self) -> Self {
        let kept = self
            .targets
            .iter()
            .filter(|(target, _)| !over.targets.iter().any(|(named, _)| named == target));
        let mut targets: Vec<_> = kept.chain(&over.targets).cloned().collect();
        targets.sort_by(|a, b| a.0.cmp(&b.0));
        Self {
            default: over.default.or(self.default),
            targets,
        }
    }

    /// The filter of the output.
    fn targets(&self) -> Targets {
        let targets = Targets::new().with_targets(self.targets.clone());
        match self.default {
            Some(default) => targets.with_default(default),
            None => targets,
        }
    }
}

/// Changes the log level while the driver runs. Returned by [`init`].
///
/// A user cannot set environment variables for a driver that runs on the Remote. A driver can
/// offer the log level as an expert option of its setup instead: the level the user chooses
/// overrides the default level until the user sets it back (see
/// [`override_level`](Self::override_level)).
#[derive(Debug, Clone)]
pub struct LogHandle {
    filter: reload::Handle<Targets, Registry>,
    /// The levels without a filter of the driver: the built-in ones and those of `RUST_LOG`,
    /// with the default level.
    base: Filter,
    /// The level from `RUST_LOG`, the code, `UC_LOG_LEVEL` or info.
    default: Level,
    /// What the user chose instead of the default, as in the file.
    overridden: Arc<Mutex<Option<Choice>>>,
    /// Where the filter the user chose is kept.
    file: PathBuf,
    /// The targets of the driver's own code, see [`with_driver_targets`](Self::with_driver_targets),
    /// shared by the clones.
    driver_targets: Arc<Mutex<Vec<String>>>,
}

/// The value of [`LogHandle::override_field`] that sets the level back to the default.
pub const DEFAULT_LEVEL: &str = "default";

/// How the values of the driver items of the override field start: `driver:debug`.
const DRIVER_CHOICE: &str = "driver:";

/// An override as it is kept: a filter, or a level for the driver's targets, whatever they are
/// when the driver runs.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Choice {
    Filter(Filter),
    Driver(Level),
}

impl Choice {
    /// The text of the choice: the value of its item in the override field, and what the file
    /// keeps.
    fn text(&self) -> String {
        match self {
            Self::Filter(filter) => filter.to_string(),
            Self::Driver(level) => format!("{DRIVER_CHOICE}{level}"),
        }
    }
}

impl FromStr for Choice {
    type Err = UnknownFilter;

    fn from_str(text: &str) -> Result<Self, UnknownFilter> {
        // Only `driver:` and a level: `driver::net=debug` is a filter of the crate `driver`.
        let driver = text.trim().strip_prefix(DRIVER_CHOICE);
        match driver.and_then(|level| level.parse().ok()) {
            Some(level) => Ok(Self::Driver(level)),
            None => text.parse().map(Self::Filter),
        }
    }
}

/// An answer to the override field that cannot be applied.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum OverrideError {
    /// The value is none of the items the field offers.
    #[error("not a value of the field")]
    NotOffered,
    /// The override is applied, but cannot be kept.
    #[error(transparent)]
    NotKept(#[from] ConfigError),
}

const LEVELS: [Level; 5] = [
    Level::Error,
    Level::Warn,
    Level::Info,
    Level::Debug,
    Level::Trace,
];

impl LogHandle {
    fn new(filter: reload::Handle<Targets, Registry>, base: Filter, default: Level) -> Self {
        Self {
            filter,
            base,
            default,
            overridden: Arc::default(),
            file: config_dir().join(LEVEL_FILE),
            driver_targets: Arc::default(),
        }
    }

    /// Names the targets of the driver's own code, usually its crate name. The field of
    /// [`override_field`](Self::override_field), and with it the log level page of the
    /// standard setup flow, then also offers debug and trace for these targets only.
    ///
    /// ```no_run
    /// // The library's lines, such as the messages with the Remote and the setup, belong in
    /// // most bug reports of a driver.
    /// let log = ucr_integration::logging::init()
    ///     .with_driver_targets([env!("CARGO_CRATE_NAME"), "ucr_integration"]);
    /// ```
    ///
    /// The library's own records, on the target `ucr_integration`, are only included when it is
    /// named, as above. A target covers every target that starts with its text: `my_driver`
    /// also covers a crate `my_driver_utils`.
    ///
    /// The choice of the user is kept as "the driver's targets", not as their names: a later
    /// version of the driver with other targets applies it to its own. Call this before the
    /// driver logs what the user wants to see: a kept choice for the driver applies from here.
    /// The targets are shared with the clones of the handle, also those made before.
    #[must_use]
    pub fn with_driver_targets<I, S>(self, targets: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        *self.targets() = targets.into_iter().map(Into::into).collect();
        if let Some(choice @ Choice::Driver(_)) = self.choice() {
            self.set_filter(&self.filter_of(&choice));
        }
        self
    }

    /// The filter of `level` for the driver's targets only, as the driver items of
    /// [`override_field`](Self::override_field) set it. Without driver targets it sets
    /// nothing.
    pub fn driver_filter(&self, level: Level) -> Filter {
        Filter::for_targets(&self.targets(), level)
    }

    /// Sets the log level from now on, until the driver ends, as a filter of this level: the
    /// levels per target of `RUST_LOG` stay, see [`set_filter`](Self::set_filter).
    pub fn set_level(&self, level: Level) {
        self.set_filter(&level.into());
    }

    /// Sets the levels of the filter from now on, until the driver ends, in place of a filter
    /// set before, or of the override. The levels are computed again from the layers: the
    /// built-in level of `mdns_sd`, then `RUST_LOG`, then this filter. Its default level, if it
    /// has one, replaces the default level, and each target it names gets its level. Every
    /// other target has the level it has without a filter of the driver: nothing of a filter
    /// set before stays. A kept override applies again at the next start.
    ///
    /// ```no_run
    /// # fn example(log: ucr_integration::logging::LogHandle) -> Result<(), ucr_integration::logging::UnknownFilter> {
    /// // Debug for the driver; the others stay at the default level.
    /// log.set_filter(&"my_driver=debug".parse()?);
    /// # Ok(())
    /// # }
    /// ```
    pub fn set_filter(&self, filter: &Filter) {
        // An error means the subscriber is gone, and with it the output.
        let _ = self.filter.reload(self.base.merged(filter).targets());
    }

    /// Sets the levels without a filter of the driver again.
    fn set_base(&self) {
        let _ = self.filter.reload(self.base.targets());
    }

    /// The current log level, apart from the levels per target of `RUST_LOG`.
    pub fn level(&self) -> Level {
        let filter = self.filter.with_current(Targets::default_level);
        filter
            .ok()
            .flatten()
            .and_then(Level::of)
            .unwrap_or(Level::Error)
    }

    /// The level the driver has without an override: the one in `RUST_LOG`, or else the one
    /// given in code, or else the one in `UC_LOG_LEVEL`, or else info.
    pub fn default_level(&self) -> Level {
        self.default
    }

    /// The level the user chose instead of the default, if the override is a level and no
    /// more; see [`overridden_filter`](Self::overridden_filter).
    pub fn overridden_level(&self) -> Option<Level> {
        match self.choice()? {
            Choice::Filter(filter) if filter.targets.is_empty() => filter.level(),
            _ => None,
        }
    }

    /// The filter the user chose instead of the default, if any. A choice of the driver items
    /// is the filter of the driver's targets now.
    pub fn overridden_filter(&self) -> Option<Filter> {
        self.choice().map(|choice| self.filter_of(&choice))
    }

    /// The driver's targets.
    fn targets(&self) -> std::sync::MutexGuard<'_, Vec<String>> {
        self.driver_targets
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn choice(&self) -> Option<Choice> {
        self.overridden
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// The filter a choice stands for now.
    fn filter_of(&self, choice: &Choice) -> Filter {
        match choice {
            Choice::Filter(filter) => filter.clone(),
            Choice::Driver(level) => self.driver_filter(*level),
        }
    }

    /// Overrides the default level with `level` from now on, also after the driver starts
    /// again; `None` sets the default level again. See
    /// [`override_filter`](Self::override_filter), with a filter of this level.
    ///
    /// # Errors
    ///
    /// [`ConfigError`] if the file cannot be written or removed. The level is set all the
    /// same, until the driver ends.
    pub async fn override_level(&self, level: Option<Level>) -> Result<(), ConfigError> {
        self.override_filter(level.map(Filter::from)).await
    }

    /// Overrides the default with `filter` from now on, also after the driver starts again;
    /// `None` sets the default again. The filter applies as with
    /// [`set_filter`](Self::set_filter). The override is kept in the file `log_level.json` of
    /// the [configuration directory](crate::config::config_dir), and [`init`] starts with it.
    /// A filter without levels, such as [`driver_filter`](Self::driver_filter) without driver
    /// targets, sets the default again, as `None` does.
    ///
    /// # Errors
    ///
    /// [`ConfigError`] if the file cannot be written or removed. The filter is set all the
    /// same, until the driver ends.
    pub async fn override_filter(&self, filter: Option<Filter>) -> Result<(), ConfigError> {
        // A filter without levels, such as `driver_filter` without targets, is no override.
        let filter = filter.filter(|filter| !filter.is_empty());
        self.keep(filter.map(Choice::Filter)).await
    }

    /// Whether `value` is one of the values of [`override_field`](Self::override_field), as a
    /// page checks the answer before it applies it.
    pub fn offers(&self, value: &str) -> bool {
        value == DEFAULT_LEVEL
            || self
                .override_items()
                .iter()
                .any(|(offered, _)| offered == value)
    }

    /// Applies and keeps the override of a value of [`override_field`](Self::override_field):
    /// [`DEFAULT_LEVEL`] sets the default again; a level or a filter overrides it; a driver
    /// item sets its level for the driver's targets, and is kept as such.
    ///
    /// ```
    /// # use ucr_integration::logging::LogHandle;
    /// # use ucr_integration::setup::{Form, SetupContext, SetupError};
    /// # async fn flow(mut ctx: SetupContext, log: LogHandle) -> Result<(), SetupError> {
    /// let field = log.override_field("log_level", "Log level", "Default");
    /// let form = Form::new("Settings").field(field);
    /// let mut input = ctx.ask(form.clone()).await?;
    /// while !log.offers(input.text("log_level")?) {
    ///     input = ctx.ask_again(form.clone(), "Not in the list").await?;
    /// }
    /// log.override_from_field(input.text("log_level")?)
    ///     .await
    ///     .map_err(|error| SetupError::other(error.to_string()))?;
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// [`OverrideError::NotOffered`] if the value is none of the field's, and nothing changes;
    /// [`OverrideError::NotKept`] if the file cannot be written or removed, and the override
    /// applies all the same, until the driver ends.
    pub async fn override_from_field(&self, value: &str) -> Result<(), OverrideError> {
        if !self.offers(value) {
            return Err(OverrideError::NotOffered);
        }
        let choice = match value {
            DEFAULT_LEVEL => None,
            text => Some(text.parse().map_err(|_| OverrideError::NotOffered)?),
        };
        Ok(self.keep(choice).await?)
    }

    /// Applies and keeps the choice, or the default for `None`.
    async fn keep(&self, choice: Option<Choice>) -> Result<(), ConfigError> {
        match &choice {
            Some(choice) => self.set_filter(&self.filter_of(choice)),
            None => self.set_base(),
        }
        let text = choice.as_ref().map(Choice::text);
        *self
            .overridden
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = choice;
        let store = ConfigStore::<String>::at(&self.file);
        match text {
            Some(text) => store.store(&text).await,
            None => store.remove().await,
        }
    }

    /// A field for a setup page that lets the user choose the log level, with the current
    /// level selected. The value of the field is the name of the level:
    ///
    /// ```
    /// # use ucr_integration::logging::LogHandle;
    /// # use ucr_integration::setup::{Form, SetupContext, SetupError};
    /// # async fn flow(mut ctx: SetupContext, log: LogHandle) -> Result<(), SetupError> {
    /// let form = Form::new("Settings").field(log.level_field("log_level", "Log level"));
    /// let input = ctx.ask(form).await?;
    /// log.set_level(input.parse("log_level")?);
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// The level is that of the running driver. To keep it after a restart, use
    /// [`override_field`](Self::override_field) and
    /// [`override_from_field`](Self::override_from_field).
    pub fn level_field(&self, id: impl Into<String>, label: impl Into<Text>) -> DropdownField {
        let items = LEVELS.map(|level| (level.name(), level.name()));
        Field::dropdown(id, label, items).selected(self.level().name())
    }

    /// A field for a setup page that lets the user override the default level: its first
    /// item, with the value [`DEFAULT_LEVEL`] and the text `default`, means no override, the
    /// others are the levels by their names. With
    /// [`with_driver_targets`](Self::with_driver_targets), two more items set debug and trace
    /// for the driver's targets only, with texts in the languages of the library; their values
    /// are `driver:debug` and `driver:trace`. An override that is none of the items, set with
    /// [`override_filter`](Self::override_filter), is listed as the last item with its text.
    /// The override is selected, or else the first item. The value of another item is the text
    /// of its filter, such as the level name. Check an answer with [`offers`](Self::offers) and
    /// apply it with [`override_from_field`](Self::override_from_field).
    pub fn override_field(
        &self,
        id: impl Into<String>,
        label: impl Into<Text>,
        default: impl Into<Text>,
    ) -> DropdownField {
        let mut items = vec![(DEFAULT_LEVEL.to_owned(), default.into())];
        items.extend(self.override_items());
        let selected = self
            .choice()
            .map_or_else(|| DEFAULT_LEVEL.to_owned(), |choice| choice.text());
        Field::dropdown(id, label, items).selected(selected)
    }

    /// The items of the override field after `default`: the levels, the driver's targets,
    /// and the override if it is none of them.
    fn override_items(&self) -> Vec<(String, Text)> {
        let levels = LEVELS.map(|level| (level.name().to_owned(), Text::from(level.name())));
        let mut items: Vec<(String, Text)> = levels.into();
        if !self.targets().is_empty() {
            let texts = crate::i18n::Catalog::library();
            for (level, key) in [
                (Level::Debug, "setup.log_level.driver_debug"),
                (Level::Trace, "setup.log_level.driver_trace"),
            ] {
                items.push((Choice::Driver(level).text(), texts.text(key)));
            }
        }
        if let Some(choice) = self.choice() {
            let text = choice.text();
            if !items.iter().any(|(value, _)| *value == text) {
                items.push((text.clone(), Text::from(text)));
            }
        }
        items
    }
}

/// Sets up the log output of the process, with the level of the environment variable
/// `UC_LOG_LEVEL` (`trace`, `debug`, `info`, `warn` or `error`), or else info, as the
/// default. A level the user chose with [`LogHandle::override_level`] overrides it.
///
/// `RUST_LOG` takes precedence: its level, such as `debug` in `RUST_LOG=debug,mdns_sd=trace`, is
/// the default, and its levels per target, such as `mdns_sd=trace`, apply in addition, also when
/// the level changes. Without a level for it in `RUST_LOG`, `mdns_sd` logs at most at info,
/// whatever the level of the driver: below it floods the output. It is read in the form of [`Targets`]: a level, and `target=level`
/// entries, separated by commas; the span and field filters of `EnvFilter` are not supported.
/// Empty entries are left out, and an empty `RUST_LOG` counts as not set. A value that cannot be
/// read, such as an unknown level, is ignored with a warning.
///
/// The output goes to standard output. If systemd sends it to the journal, as on the Remote,
/// every line starts with the priority of its level (`<3>` for an error, for example) and has
/// no timestamp, since the journal records both. Info lines have the priority 5 (notice), and
/// debug and trace lines 6 (informational), since the journal of the Remote does not store
/// priority 7 (debug). Otherwise a line has the time and the level,
/// in colour if the output is a terminal.
///
/// With the feature `journald`, records are sent to the journal over its socket instead of
/// as lines, when the output of the process is the stream systemd connected to the journal
/// and the journal can be reached. A record then keeps its fields, which `journalctl` can
/// filter by (with the prefix `F_`), and a message of several lines stays one entry. The
/// priorities are the same. Where the journal cannot be reached, the lines are written.
///
/// Call it once, at the start of `main`.
///
/// # Panics
///
/// If the process has a log output already, from this function or from `tracing` or `log`.
pub fn init() -> LogHandle {
    let level = std::env::var(LEVEL_VARIABLE).ok();
    init_with_level(
        level
            .and_then(|level| level.parse().ok())
            .unwrap_or(Level::Info),
    )
}

/// The choice in the file, if there is one: a level kept by an earlier version is a filter too.
fn stored_choice(file: &std::path::Path) -> Result<Option<Choice>, String> {
    let content = match std::fs::read(file) {
        Ok(content) => content,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("{}: {error}", file.display())),
    };
    let text: String = serde_json::from_slice(&content)
        .map_err(|_| format!("{}: not a log filter", file.display()))?;
    text.parse()
        .map(Some)
        .map_err(|_| format!("{}: not a log filter", file.display()))
}

/// Sets up the log output of the process as [`init`] does, with the given level as the
/// default unless `RUST_LOG` has a level. A level the user chose with
/// [`LogHandle::override_level`] overrides it.
///
/// # Panics
///
/// If the process has a log output already.
pub fn init_with_level(level: Level) -> LogHandle {
    let rust_log = std::env::var(FILTER_VARIABLE).ok();
    let (targets, unread) = match rust_log.as_deref().and_then(parse_filter) {
        Some(Ok(targets)) => (targets, None),
        Some(Err(error)) => (Targets::new(), Some(error)),
        None => (Targets::new(), None),
    };
    let log = output(level, targets);
    if let Some(error) = unread {
        tracing::warn!(%error, "RUST_LOG is ignored");
    }
    match stored_choice(&log.file) {
        Ok(stored) => {
            // A choice for the driver applies once it names its targets.
            if let Some(stored) = &stored {
                log.set_filter(&log.filter_of(stored));
            }
            *log.overridden
                .lock()
                .unwrap_or_else(PoisonError::into_inner) = stored;
        }
        Err(error) => tracing::warn!(%error, "the chosen log filter is ignored"),
    }
    log
}

/// The levels of a value of `RUST_LOG`, without its empty entries, or `None` if it has none:
/// `Targets` reads an empty value, or one that ends with a comma, as the level error.
fn parse_filter(value: &str) -> Option<Result<Targets, ParseError>> {
    let entries: Vec<&str> = value
        .split(',')
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .collect();
    (!entries.is_empty()).then(|| entries.join(",").parse())
}

/// The levels without a filter of the driver, and the default level: that of `targets` if it
/// has one, else `level`. The levels of `targets` are laid over the built-in ones.
fn filter(level: Level, targets: &Targets) -> (Filter, Level) {
    let quiet = QUIET_TARGETS
        .into_iter()
        .map(|(target, level)| (target.to_owned(), level.filter()));
    let built_in = Filter {
        default: Some(level.filter()),
        targets: quiet.collect(),
    };
    let base = built_in.merged(&Filter::of(targets));
    let default = base.level().unwrap_or(level);
    (base, default)
}

/// Installs the log output with the level and the levels per target: to the journal, or lines.
fn output(level: Level, targets: Targets) -> LogHandle {
    let journal_stream = std::env::var(JOURNAL_VARIABLE).ok();
    let journal_stream = journal_stream.filter(|stream| !stream.is_empty());
    #[cfg(feature = "journald")]
    if let Some(journal) = journal_stream.as_deref().and_then(journald::layer) {
        let (base, default) = filter(level, &targets);
        let (filter, handle) = reload::Layer::new(base.targets());
        Registry::default().with(filter).with(journal).init();
        return LogHandle::new(handle, base, default);
    }
    let journal = journal_stream.is_some();
    let colours = !journal && std::io::stdout().is_terminal();
    let (subscriber, log) = subscriber(level, targets, journal, colours, std::io::stdout);
    // Also takes the records of the `log` facade.
    subscriber.init();
    log
}

/// The log output: a level that can be changed, and lines in the format for the journal or for
/// a terminal.
fn subscriber<W>(
    level: Level,
    targets: Targets,
    journal: bool,
    colours: bool,
    writer: W,
) -> (impl Subscriber + Send + Sync + 'static, LogHandle)
where
    W: for<'a> MakeWriter<'a> + Send + Sync + 'static,
{
    let (base, default) = filter(level, &targets);
    let (filter, handle) = reload::Layer::new(base.targets());
    let lines = tracing_subscriber::fmt::layer().with_writer(writer);
    let lines = if journal {
        let format = Format::default().without_time().with_level(false);
        lines.with_ansi(false).event_format(Journal(format)).boxed()
    } else {
        lines.with_ansi(colours).boxed()
    };
    let subscriber = Registry::default().with(filter).with(lines);
    (subscriber, LogHandle::new(handle, base, default))
}

/// Records sent to the journal over its socket.
#[cfg(feature = "journald")]
mod journald {
    use tracing_journald::{Layer, Priority, PriorityMappings};

    /// The output to the journal, if `stream`, the value of `JOURNAL_STREAM`, says that the
    /// output of this process goes there, and the journal answers.
    pub(super) fn layer(stream: &str) -> Option<Layer> {
        if !is_output_of_process(stream) {
            return None;
        }
        // An error means that the socket of the journal cannot be reached.
        let layer = tracing_journald::layer().ok()?;
        // The priorities of the lines with a prefix, one level up from info on (#160).
        Some(layer.with_priority_mappings(PriorityMappings {
            error: Priority::Error,
            warn: Priority::Warning,
            info: Priority::Notice,
            debug: Priority::Informational,
            trace: Priority::Informational,
        }))
    }

    /// The device and the inode of a stream, as systemd writes them: `8:12345`.
    pub(super) fn device_and_inode(stream: &str) -> Option<(u64, u64)> {
        let (device, inode) = stream.split_once(':')?;
        Some((device.parse().ok()?, inode.parse().ok()?))
    }

    /// Whether the standard output or the standard error of the process is the stream.
    /// systemd leaves the variable to the processes a service starts, whose output may go
    /// elsewhere.
    #[cfg(unix)]
    fn is_output_of_process(stream: &str) -> bool {
        use std::fs::File;
        use std::os::fd::{AsFd, BorrowedFd};
        use std::os::unix::fs::MetadataExt;

        let Some(stream) = device_and_inode(stream) else {
            return false;
        };
        let is_stream = |output: BorrowedFd<'_>| {
            // A copy of the descriptor, closed again with the file.
            let output = output.try_clone_to_owned().map(File::from);
            let metadata = output.and_then(|output| output.metadata());
            metadata.is_ok_and(|metadata| (metadata.dev(), metadata.ino()) == stream)
        };
        is_stream(std::io::stdout().as_fd()) || is_stream(std::io::stderr().as_fd())
    }

    #[cfg(not(unix))]
    fn is_output_of_process(_stream: &str) -> bool {
        false
    }
}

/// Writes a line as systemd expects it on the output of a service: with the priority of the
/// line in front. Each line becomes an entry of its own, so a record with line breaks is written
/// on one line, with spaces in place of the breaks.
struct Journal<F>(F);

impl<S, N, F> FormatEvent<S, N> for Journal<F>
where
    S: Subscriber + for<'a> LookupSpan<'a>,
    N: for<'a> FormatFields<'a> + 'static,
    F: FormatEvent<S, N>,
{
    fn format_event(
        &self,
        ctx: &FmtContext<'_, S, N>,
        mut writer: Writer<'_>,
        event: &Event<'_>,
    ) -> fmt::Result {
        // The priorities of syslog: 3 error, 4 warning, 5 notice, 6 informational.
        // Workaround for #160: the journal of the Remote does not store priority 7, so info is
        // a notice and debug and trace are informational. Revert to 6 and 7 once the runtime
        // stores the debug level of drivers.
        let priority = match *event.metadata().level() {
            tracing::Level::ERROR => "<3>",
            tracing::Level::WARN => "<4>",
            tracing::Level::INFO => "<5>",
            tracing::Level::DEBUG | tracing::Level::TRACE => "<6>",
        };
        writer.write_str(priority)?;
        let mut record = String::new();
        self.0.format_event(ctx, Writer::new(&mut record), event)?;
        // The line break that ends the record stays.
        let record = record.strip_suffix('\n').unwrap_or(&record);
        let record = record.replace(['\n', '\r', '\0'], " ");
        writeln!(writer, "{record}")
    }
}

#[cfg(test)]
mod tests {
    use std::io;
    use std::sync::{Arc, Mutex};

    use tracing::{debug, error, info, info_span, trace, warn};

    use super::*;

    /// Collects the log output.
    #[derive(Clone, Default)]
    struct Output(Arc<Mutex<Vec<u8>>>);

    impl Output {
        fn lines(&self) -> Vec<String> {
            let text = String::from_utf8(self.0.lock().unwrap().clone()).unwrap();
            text.lines().map(str::to_owned).collect()
        }
    }

    impl io::Write for Output {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl<'a> MakeWriter<'a> for Output {
        type Writer = Self;

        fn make_writer(&'a self) -> Self::Writer {
            self.clone()
        }
    }

    /// Runs `log` with the log output of the given kind and returns the lines and the handle.
    fn capture(level: Level, journal: bool, log: impl FnOnce(&LogHandle)) -> Vec<String> {
        let output = Output::default();
        let (subscriber, handle) =
            subscriber(level, Targets::new(), journal, false, output.clone());
        tracing::subscriber::with_default(subscriber, || log(&handle));
        output.lines()
    }

    #[tokio::test]
    async fn an_override_is_kept_until_it_is_set_back() {
        let dir = std::env::temp_dir().join(format!("ucr-log-level-{}", std::process::id()));
        let (_subscriber, mut log) =
            subscriber(Level::Info, Targets::new(), false, false, io::sink);
        log.file = dir.join(LEVEL_FILE);
        assert_eq!(stored_choice(&log.file), Ok(None));
        let selected = |log: &LogHandle| {
            let field = Field::from(log.override_field("log_level", "Log level", "Default"));
            serde_json::to_value(field.0).unwrap()["field"]["dropdown"]["value"].clone()
        };
        assert_eq!(selected(&log), "default");

        log.override_level(Some(Level::Debug)).await.unwrap();
        assert_eq!(
            (log.level(), log.overridden_level()),
            (Level::Debug, Some(Level::Debug))
        );
        // A level is kept as before: its name.
        assert_eq!(std::fs::read_to_string(&log.file).unwrap(), "\"debug\"");
        assert_eq!(
            stored_choice(&log.file),
            Ok(Some(Choice::Filter(Level::Debug.into())))
        );
        assert_eq!(selected(&log), "debug");

        // A filter is kept as its text; it is no level.
        let filter: Filter = "my_driver=debug".parse().unwrap();
        log.override_filter(Some(filter.clone())).await.unwrap();
        assert_eq!(
            std::fs::read_to_string(&log.file).unwrap(),
            "\"my_driver=debug\""
        );
        assert_eq!(
            stored_choice(&log.file),
            Ok(Some(Choice::Filter(filter.clone())))
        );
        assert_eq!(log.overridden_filter(), Some(filter));
        assert_eq!((log.level(), log.overridden_level()), (Level::Info, None));

        // Back to the default: the file is gone.
        log.override_level(None).await.unwrap();
        assert_eq!((log.level(), log.overridden_level()), (Level::Info, None));
        assert_eq!(log.overridden_filter(), None);
        assert_eq!(stored_choice(&log.file), Ok(None));

        // What the user may have edited by hand, and what an earlier version kept.
        for (content, expected) in [
            ("\"WARNING\"", Some("warn")),
            ("\"info,noisy=off\"", Some("info,noisy=off")),
            ("\"info,noisy=loud\"", None),
            ("\"driver:debug\"", Some("driver:debug")),
            ("\"driver:loud\"", Some("driver:loud=trace")),
            // A filter of the crate `driver`, not a driver item.
            ("\"driver::net=debug\"", Some("driver::net=debug")),
            ("\"\"", None),
            ("debug", None),
        ] {
            std::fs::write(&log.file, content).unwrap();
            let stored = stored_choice(&log.file).ok().flatten();
            let stored = stored.map(|choice| choice.text());
            assert_eq!(stored.as_deref(), expected, "{content}");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn an_empty_filter_is_no_override_and_clones_share_the_targets() {
        let dir = std::env::temp_dir().join(format!("ucr-log-empty-{}", std::process::id()));
        let output = Output::default();
        let (_, mut log) = subscriber(Level::Info, Targets::new(), true, false, output);
        log.file = dir.join(LEVEL_FILE);

        // Without driver targets the driver filter has no levels: nothing is kept.
        let empty = log.driver_filter(Level::Debug);
        log.override_filter(Some(empty)).await.unwrap();
        assert_eq!(log.overridden_filter(), None);
        assert!(!log.file.exists());

        // A clone made before the targets are named knows them.
        let clone = log.clone();
        assert!(!clone.offers("driver:debug"));
        let _log = log.with_driver_targets(["my_driver"]);
        assert!(clone.offers("driver:debug"));
        assert_eq!(
            clone.driver_filter(Level::Debug).to_string(),
            "my_driver=debug"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    fn choices() -> impl proptest::strategy::Strategy<Value = Choice> {
        use proptest::prelude::*;
        let level = proptest::sample::select(LEVELS.to_vec());
        let filter_level =
            proptest::sample::select(vec!["off", "error", "warn", "info", "debug", "trace"]);
        let target = prop_oneof![
            Just("driver".to_owned()),
            Just("driver::net".to_owned()),
            "[a-z][a-z_]{0,7}(::[a-z][a-z_]{0,7})?",
        ];
        let entries = proptest::collection::vec((target, filter_level.clone()), 0..4);
        let filter = (proptest::option::of(filter_level), entries).prop_filter_map(
            "a filter with levels",
            |(default, targets)| {
                let targets = targets
                    .iter()
                    .map(|(target, level)| format!("{target}={level}"));
                let text: Vec<String> = default
                    .map(str::to_owned)
                    .into_iter()
                    .chain(targets)
                    .collect();
                let filter: Filter = text.join(",").parse().ok()?;
                (!filter.is_empty()).then_some(Choice::Filter(filter))
            },
        );
        prop_oneof![level.prop_map(Choice::Driver), filter]
    }

    proptest::proptest! {
        #[test]
        fn the_kept_text_of_a_choice_is_read_as_the_same_choice(choice in choices()) {
            let kept = serde_json::to_string(&choice.text()).unwrap();
            let text: String = serde_json::from_str(&kept).unwrap();
            proptest::prop_assert_eq!(text.parse::<Choice>(), Ok(choice));
        }
    }

    #[tokio::test]
    async fn a_choice_of_the_field_is_checked_applied_and_kept() {
        let dir = std::env::temp_dir().join(format!("ucr-log-choice-{}", std::process::id()));
        let output = Output::default();
        let (output_of, log) = subscriber(Level::Info, Targets::new(), true, false, output.clone());
        let mut log = log.with_driver_targets(["my_driver", "ucr_integration"]);
        log.file = dir.join(LEVEL_FILE);
        let _default = tracing::subscriber::set_default(output_of);

        // Only what the field offers.
        for value in ["default", "debug", "driver:debug", "driver:trace"] {
            assert!(log.offers(value), "{value}");
        }
        for value in ["my_driver=debug", "driver:loud", "other=trace", ""] {
            assert!(!log.offers(value), "{value}");
            assert!(matches!(
                log.override_from_field(value).await,
                Err(OverrideError::NotOffered)
            ));
        }
        assert_eq!(log.overridden_filter(), None);

        // Debug for the driver: kept as such, applied to the targets the driver has now.
        log.override_from_field("driver:debug").await.unwrap();
        assert_eq!(
            std::fs::read_to_string(&log.file).unwrap(),
            "\"driver:debug\""
        );
        assert_eq!(
            log.overridden_filter().map(|filter| filter.to_string()),
            Some("my_driver=debug,ucr_integration=debug".to_owned())
        );
        assert_eq!(
            log.overridden_filter(),
            Some(log.driver_filter(Level::Debug))
        );
        assert_eq!(log.overridden_level(), None);
        debug!(target: "ucr_integration::server", "shown 1");
        debug!(target: "other", "hidden");

        // A later version of the driver with another target: the kept choice applies to it.
        let log = log.with_driver_targets(["my_driver", "my_protocol"]);
        debug!(target: "my_protocol", "shown 2");
        debug!(target: "ucr_integration", "hidden");

        // Then the default: the driver's targets have the levels without a filter again.
        log.override_from_field("default").await.unwrap();
        assert_eq!(log.overridden_filter(), None);
        debug!(target: "my_driver", "hidden");
        info!(target: "my_driver", "shown 3");
        assert!(!log.file.exists());
        std::fs::remove_dir_all(dir).unwrap();

        let lines = output.lines();
        let shown: Vec<_> = lines
            .iter()
            .map(|line| line.rsplit(' ').next().unwrap())
            .collect();
        assert_eq!(shown, ["1", "2", "3"], "{lines:?}");
    }

    #[test]
    fn journal_lines_start_with_their_priority() {
        let lines = capture(Level::Trace, true, |_| {
            error!("an error");
            warn!("a warning");
            info!("an info");
            debug!("a debug line");
            trace!("a trace line");
        });
        let prefixes: Vec<_> = lines.iter().map(|line| &line[..3]).collect();
        assert_eq!(prefixes, ["<3>", "<4>", "<5>", "<6>", "<6>"]);
        assert!(lines[0].ends_with("an error"), "{}", lines[0]);
    }

    #[test]
    fn a_journal_record_with_line_breaks_stays_one_line() {
        let lines = capture(Level::Info, true, |_| {
            error!(detail = "a\nb", "first\r\nsecond\0third");
            info!("next");
        });
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(lines[0].starts_with("<3>"), "{}", lines[0]);
        assert!(lines[0].contains("first  second third"), "{}", lines[0]);
        assert!(lines[1].starts_with("<5>"), "{}", lines[1]);
    }

    #[test]
    fn journal_lines_have_no_time_level_or_colour() {
        let lines = capture(Level::Info, true, |_| {
            let span = info_span!("conn", id = 7);
            let _entered = span.enter();
            info!(answer = 42, "an info");
        });
        assert_eq!(lines.len(), 1);
        let line = &lines[0];
        // The priority, the span with its fields, the target, the message with its fields.
        assert!(line.starts_with("<5>conn{id=7}: "), "{line}");
        assert!(line.ends_with("an info answer=42"), "{line}");
        assert!(!line.contains("INFO") && !line.contains('\u{1b}'), "{line}");
        assert!(!line.contains("20"), "a timestamp? {line}");
    }

    #[test]
    fn terminal_lines_have_time_and_level() {
        let lines = capture(Level::Info, false, |_| info!("an info"));
        assert_eq!(lines.len(), 1);
        let line = &lines[0];
        assert!(
            line.contains(" INFO ") && line.ends_with("an info"),
            "{line}"
        );
        // An RFC 3339 timestamp comes first.
        assert!(line.starts_with("20") && line.contains('T'), "{line}");
        assert!(!line.starts_with('<'), "{line}");
    }

    #[test]
    fn the_level_filters_and_can_be_changed() {
        let lines = capture(Level::Warn, true, |log| {
            assert_eq!(log.level(), Level::Warn);
            info!("hidden");
            warn!("shown");

            log.set_level(Level::Debug);
            assert_eq!(log.level(), Level::Debug);
            debug!("shown now");
            trace!("still hidden");

            log.set_level(Level::Error);
            assert_eq!(log.level(), Level::Error);
            warn!("hidden again");
        });
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(
            lines[0].ends_with("shown") && lines[1].ends_with("shown now"),
            "{lines:?}"
        );
    }

    #[test]
    fn rust_log_sets_the_default_and_the_levels_per_target() {
        let output = Output::default();
        let targets: Targets = "debug,noisy=warn".parse().unwrap();
        let (output_of, log) = subscriber(Level::Info, targets, true, false, output.clone());
        tracing::subscriber::with_default(output_of, || {
            // The level of RUST_LOG, not the one from the code.
            assert_eq!(
                (log.default_level(), log.level()),
                (Level::Debug, Level::Debug)
            );
            debug!("shown");
            info!(target: "noisy::part", "hidden");
            warn!(target: "noisy", "shown");

            // A new level keeps the levels per target.
            log.set_level(Level::Trace);
            assert_eq!(log.level(), Level::Trace);
            trace!("shown at trace");
            debug!(target: "noisy", "still hidden");
        });
        let lines = output.lines();
        assert_eq!(lines.len(), 3, "{lines:?}");
        assert!(lines[2].ends_with("shown at trace"), "{lines:?}");

        // Only levels per target: the level from the code stays the default.
        let targets: Targets = "noisy=warn".parse().unwrap();
        let (_subscriber, log) = subscriber(Level::Warn, targets, true, false, io::sink);
        assert_eq!(
            (log.default_level(), log.level()),
            (Level::Warn, Level::Warn)
        );

        // A value that cannot be read: an unknown level.
        assert!(parse_filter("debug,noisy=loud").unwrap().is_err());

        // Empty entries are left out, and without entries `RUST_LOG` counts as not set.
        for empty in ["", " ", ",", " , ,"] {
            assert!(parse_filter(empty).is_none(), "{empty:?}");
        }
        for (value, level) in [("info,", "info"), (",debug", "debug"), ("warn,,", "warn")] {
            let targets = parse_filter(value).unwrap().unwrap();
            assert_eq!(
                targets.default_level().map(|level| level.to_string()),
                Some(level.to_owned()),
                "{value:?}"
            );
        }
        let targets = parse_filter("info,,noisy=warn").unwrap().unwrap();
        assert_eq!(targets.iter().count(), 1);
    }

    #[test]
    fn mdns_sd_logs_at_most_info_unless_rust_log_names_it() {
        let output = Output::default();
        let (output_of, log) =
            subscriber(Level::Debug, Targets::new(), true, false, output.clone());
        tracing::subscriber::with_default(output_of, || {
            debug!(target: "mdns_sd::service_daemon", "hidden");
            info!(target: "mdns_sd::service_daemon", "shown");
            debug!("shown");
            // Also after the level changed.
            log.set_level(Level::Trace);
            trace!(target: "mdns_sd", "hidden");
        });
        let lines = output.lines();
        assert_eq!(lines.len(), 2, "{lines:?}");

        // RUST_LOG names it.
        let output = Output::default();
        let targets: Targets = "info,mdns_sd=debug".parse().unwrap();
        let (output_of, _log) = subscriber(Level::Info, targets, true, false, output.clone());
        tracing::subscriber::with_default(output_of, || {
            debug!(target: "mdns_sd::service_daemon", "shown");
            trace!(target: "mdns_sd::service_daemon", "hidden");
        });
        assert_eq!(output.lines().len(), 1);
    }

    #[test]
    fn a_filter_is_read_and_written_as_rust_log() {
        let read = |text: &str| text.parse::<Filter>().map(|filter| filter.to_string());
        assert_eq!(read("info"), Ok("info".to_owned()));
        // The default level first, the targets by name, empty entries left out.
        assert_eq!(
            read(" b=warn,, info , a=debug,"),
            Ok("info,a=debug,b=warn".to_owned())
        );
        // A target without a level is at trace, as in `RUST_LOG`; `off` is a level.
        assert_eq!(read("noisy"), Ok("noisy=trace".to_owned()));
        assert_eq!(read("noisy=off"), Ok("noisy=off".to_owned()));
        // A level in any case, as `Level` reads it; another word is a target.
        assert_eq!(read("WARNING,a=debug"), Ok("warn,a=debug".to_owned()));
        assert_eq!(read("loud"), Ok("loud=trace".to_owned()));
        for text in ["", " , ", "info,noisy=loud", "a=b=c"] {
            assert_eq!(read(text), Err(UnknownFilter), "{text:?}");
        }
        // What is written reads the same.
        let filter: Filter = "debug,a=info,b::c=trace".parse().unwrap();
        assert_eq!(filter.to_string().parse(), Ok(filter.clone()));
        assert_eq!(filter.level(), Some(Level::Debug));
        assert_eq!("a=info".parse::<Filter>().unwrap().level(), None);
        assert_eq!("off".parse::<Filter>().unwrap().level(), None);
        assert_eq!(Filter::from(Level::Warn).to_string(), "warn");
    }

    #[test]
    fn a_filter_sets_the_levels_of_the_targets_it_names() {
        let output = Output::default();
        let targets: Targets = "debug,noisy=info,my_driver::net=trace".parse().unwrap();
        let (output_of, log) = subscriber(Level::Info, targets, true, false, output.clone());
        tracing::subscriber::with_default(output_of, || {
            // A target of `RUST_LOG` named again; the default level stays.
            log.set_filter(&"noisy=trace".parse().unwrap());
            assert_eq!(log.level(), Level::Debug);
            trace!(target: "noisy", "shown 1");
            trace!("hidden");

            // A new filter replaces the one before: `noisy` is at its level of `RUST_LOG`
            // again. A more specific target of `RUST_LOG` stays.
            log.set_filter(&"warn,my_driver=debug".parse().unwrap());
            assert_eq!(log.level(), Level::Warn);
            info!(target: "noisy", "shown 2");
            debug!(target: "noisy", "hidden");
            debug!(target: "my_driver::setup", "shown 3");
            trace!(target: "my_driver::setup", "hidden");
            trace!(target: "my_driver::net", "shown 4");
            info!(target: "other", "hidden");

            // A level is a filter of the default level only.
            log.set_level(Level::Info);
            debug!(target: "my_driver", "hidden");
            info!(target: "noisy", "shown 5");

            // The built-in level of `mdns_sd`, named by a filter.
            debug!(target: "mdns_sd", "hidden");
            log.set_filter(&"mdns_sd=debug".parse().unwrap());
            debug!(target: "mdns_sd", "shown 6");
        });
        let lines = output.lines();
        let shown: Vec<_> = lines
            .iter()
            .map(|line| line.rsplit(' ').next().unwrap())
            .collect();
        assert_eq!(shown, ["1", "2", "3", "4", "5", "6"], "{lines:?}");
    }

    #[test]
    fn the_override_field_offers_the_driver_targets() {
        let (_subscriber, log) = subscriber(Level::Info, Targets::new(), false, false, io::sink);
        let items = |log: &LogHandle| {
            let field = Field::from(log.override_field("log_level", "Log level", "Default"));
            let field = serde_json::to_value(field.0).unwrap();
            let dropdown = &field["field"]["dropdown"];
            let items = dropdown["items"].as_array().unwrap().iter();
            let ids: Vec<String> = items
                .map(|item| item["id"].as_str().unwrap().to_owned())
                .collect();
            (ids, dropdown["value"].as_str().unwrap().to_owned(), field)
        };
        let levels = ["default", "error", "warn", "info", "debug", "trace"];
        assert_eq!(items(&log).0, levels);

        // The driver's targets: two more items, with the texts of the library.
        let log = log.with_driver_targets(["my_driver", "my_protocol"]);
        let (ids, selected, field) = items(&log);
        assert_eq!(ids[6..], ["driver:debug", "driver:trace"]);
        assert_eq!(selected, "default");
        let labels = &field["field"]["dropdown"]["items"];
        assert_eq!(labels[6]["label"]["en"], "Debug for this driver only");
        assert_eq!(labels[7]["label"]["de_DE"], "Trace nur für diesen Treiber");
        assert!(ids.iter().all(|id| log.offers(id)));

        // An override chosen from the field is selected; one set in code is listed too.
        *log.overridden.lock().unwrap() = Some(ids[6].parse().unwrap());
        assert_eq!(items(&log).1, ids[6]);
        *log.overridden.lock().unwrap() = Some("info,noisy=off".parse().unwrap());
        let (custom, selected, _) = items(&log);
        assert_eq!(custom.len(), 9);
        assert_eq!(
            (custom[8].as_str(), selected.as_str()),
            ("info,noisy=off", "info,noisy=off")
        );
    }

    #[test]
    fn level_names() {
        let named = |name: &str| name.parse::<Level>();
        assert_eq!(named("trace"), Ok(Level::Trace));
        assert_eq!(named("DEBUG"), Ok(Level::Debug));
        assert_eq!(named("Info"), Ok(Level::Info));
        assert_eq!(named("warn"), Ok(Level::Warn));
        assert_eq!(named("warning"), Ok(Level::Warn));
        assert_eq!(named("error"), Ok(Level::Error));
        assert_eq!(named("verbose"), Err(UnknownLevel));
        // A name that is written is read as the same level.
        for level in [
            Level::Trace,
            Level::Debug,
            Level::Info,
            Level::Warn,
            Level::Error,
        ] {
            assert_eq!(named(&level.to_string()), Ok(level));
        }
    }

    #[test]
    fn a_setup_page_can_offer_the_level() {
        use std::collections::HashMap;

        use crate::setup::{Form, InputValues, SetupErrorKind};

        capture(Level::Info, true, |log| {
            let form = Form::new("Settings").field(log.level_field("log_level", "Log level"));
            let page = serde_json::to_value(form.to_wire()).unwrap();
            let field = &page["settings"][0];
            assert_eq!(field["id"], "log_level");
            let dropdown = &field["field"]["dropdown"];
            assert_eq!(dropdown["value"], "info");
            let ids: Vec<_> = dropdown["items"].as_array().unwrap().iter().collect();
            let ids: Vec<_> = ids
                .iter()
                .map(|item| item["id"].as_str().unwrap())
                .collect();
            assert_eq!(ids, ["error", "warn", "info", "debug", "trace"]);

            // The answer of the user.
            let answer = |value: &str| {
                let values = HashMap::from([("log_level".to_owned(), value.to_owned())]);
                InputValues::new(values)
            };
            log.set_level(answer("debug").parse("log_level").unwrap());
            assert_eq!(log.level(), Level::Debug);
            let error = answer("loud").parse::<Level>("log_level").unwrap_err();
            assert_eq!(error.kind(), SetupErrorKind::InvalidInput);
            assert!(error.to_string().contains("log_level"), "{error}");
        });
    }

    #[cfg(feature = "journald")]
    #[test]
    fn the_journal_is_only_used_for_the_stream_of_the_process() {
        assert_eq!(journald::device_and_inode("8:12345"), Some((8, 12345)));
        for value in ["", "8", "8:", ":5", "a:b", "8:12345:1", "-1:5"] {
            assert_eq!(journald::device_and_inode(value), None, "{value}");
        }
        // A stream that is not an output of this process, and a value that names none.
        assert!(journald::layer("0:0").is_none());
        assert!(journald::layer("journal").is_none());
    }
}
