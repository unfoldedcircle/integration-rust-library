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
//! the default level of the driver, and its levels per target apply in addition.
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

/// Changes the log level while the driver runs. Returned by [`init`].
///
/// A user cannot set environment variables for a driver that runs on the Remote. A driver can
/// offer the log level as an expert option of its setup instead: the level the user chooses
/// overrides the default level until the user sets it back (see
/// [`override_level`](Self::override_level)).
#[derive(Debug, Clone)]
pub struct LogHandle {
    filter: reload::Handle<Targets, Registry>,
    /// The levels per target of `RUST_LOG`, which stay when the level changes.
    targets: Targets,
    /// The level from `RUST_LOG`, the code, `UC_LOG_LEVEL` or info.
    default: Level,
    /// The level the user chose instead, as in the file.
    overridden: Arc<Mutex<Option<Level>>>,
    /// Where the level the user chose is kept.
    file: PathBuf,
}

/// The value of [`LogHandle::override_field`] that sets the level back to the default.
pub const DEFAULT_LEVEL: &str = "default";

const LEVELS: [Level; 5] = [
    Level::Error,
    Level::Warn,
    Level::Info,
    Level::Debug,
    Level::Trace,
];

impl LogHandle {
    fn new(filter: reload::Handle<Targets, Registry>, targets: Targets, default: Level) -> Self {
        Self {
            filter,
            targets,
            default,
            overridden: Arc::default(),
            file: config_dir().join(LEVEL_FILE),
        }
    }

    /// Sets the log level from now on, until the driver ends. The levels per target of
    /// `RUST_LOG` stay.
    pub fn set_level(&self, level: Level) {
        // An error means the subscriber is gone, and with it the output.
        let _ = self
            .filter
            .reload(self.targets.clone().with_default(level.filter()));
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

    /// The level the user chose instead of the default, if any.
    pub fn overridden_level(&self) -> Option<Level> {
        *self
            .overridden
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Overrides the default level with `level` from now on, also after the driver starts
    /// again; `None` sets the default level again. The override is kept in the file
    /// `log_level.json` of the [configuration directory](crate::config::config_dir), and
    /// [`init`] starts with it.
    ///
    /// # Errors
    ///
    /// [`ConfigError`] if the file cannot be written or removed. The level is set all the
    /// same, until the driver ends.
    pub async fn override_level(&self, level: Option<Level>) -> Result<(), ConfigError> {
        self.set_level(level.unwrap_or(self.default));
        *self
            .overridden
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = level;
        let store = ConfigStore::<String>::at(&self.file);
        match level {
            Some(level) => store.store(&level.name().to_owned()).await,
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
    /// [`override_field`](Self::override_field) and [`override_level`](Self::override_level).
    pub fn level_field(&self, id: impl Into<String>, label: impl Into<Text>) -> DropdownField {
        let items = LEVELS.map(|level| (level.name(), level.name()));
        Field::dropdown(id, label, items).selected(self.level().name())
    }

    /// A field for a setup page that lets the user override the default level: its first
    /// item, with the value [`DEFAULT_LEVEL`] and the text `default`, means no override, the
    /// others are the levels by their names. The override is selected, or else the first
    /// item. Turn the value into an override with [`parse_override`].
    pub fn override_field(
        &self,
        id: impl Into<String>,
        label: impl Into<Text>,
        default: impl Into<Text>,
    ) -> DropdownField {
        let levels = LEVELS.map(|level| (level.name().to_owned(), Text::from(level.name())));
        let items = std::iter::once((DEFAULT_LEVEL.to_owned(), default.into())).chain(levels);
        let selected = self.overridden_level().map_or(DEFAULT_LEVEL, Level::name);
        Field::dropdown(id, label, items).selected(selected)
    }
}

/// The override a value of [`LogHandle::override_field`] stands for: `None` for
/// [`DEFAULT_LEVEL`], else the level of that name.
///
/// # Errors
///
/// [`UnknownLevel`] if the value is neither.
pub fn parse_override(value: &str) -> Result<Option<Level>, UnknownLevel> {
    match value {
        DEFAULT_LEVEL => Ok(None),
        name => name.parse().map(Some),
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

/// The level in the file, if there is one.
fn stored_level(file: &std::path::Path) -> Result<Option<Level>, String> {
    let content = match std::fs::read(file) {
        Ok(content) => content,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("{}: {error}", file.display())),
    };
    let name: String = serde_json::from_slice(&content)
        .map_err(|_| format!("{}: not the name of a level", file.display()))?;
    name.parse()
        .map(Some)
        .map_err(|_| format!("{}: not the name of a level", file.display()))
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
    match stored_level(&log.file) {
        Ok(stored) => {
            if let Some(stored) = stored {
                log.set_level(stored);
            }
            *log.overridden
                .lock()
                .unwrap_or_else(PoisonError::into_inner) = stored;
        }
        Err(error) => tracing::warn!(%error, "the chosen log level is ignored"),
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

/// The filter of the output, and the default level: that of `targets` if it has one, else
/// `level`. The quiet targets are added unless `targets` names them.
fn filter(level: Level, targets: Targets) -> (Targets, Targets, Level) {
    let named: Vec<String> = targets
        .iter()
        .map(|(target, _)| target.to_owned())
        .collect();
    let quiet = QUIET_TARGETS
        .into_iter()
        .filter(|(target, _)| !named.iter().any(|named| named == target))
        .map(|(target, level)| (target, level.filter()));
    let targets = targets.with_targets(quiet);
    let default = targets.default_level().and_then(Level::of).unwrap_or(level);
    let filter = targets.clone().with_default(default.filter());
    (filter, targets, default)
}

/// Installs the log output with the level and the levels per target: to the journal, or lines.
fn output(level: Level, targets: Targets) -> LogHandle {
    let journal_stream = std::env::var(JOURNAL_VARIABLE).ok();
    let journal_stream = journal_stream.filter(|stream| !stream.is_empty());
    #[cfg(feature = "journald")]
    if let Some(journal) = journal_stream.as_deref().and_then(journald::layer) {
        let (filter, targets, default) = filter(level, targets);
        let (filter, handle) = reload::Layer::new(filter);
        Registry::default().with(filter).with(journal).init();
        return LogHandle::new(handle, targets, default);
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
    let (filter, targets, default) = filter(level, targets);
    let (filter, handle) = reload::Layer::new(filter);
    let lines = tracing_subscriber::fmt::layer().with_writer(writer);
    let lines = if journal {
        let format = Format::default().without_time().with_level(false);
        lines.with_ansi(false).event_format(Journal(format)).boxed()
    } else {
        lines.with_ansi(colours).boxed()
    };
    let subscriber = Registry::default().with(filter).with(lines);
    (subscriber, LogHandle::new(handle, targets, default))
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
        assert_eq!(stored_level(&log.file), Ok(None));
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
        assert_eq!(std::fs::read_to_string(&log.file).unwrap(), "\"debug\"");
        assert_eq!(stored_level(&log.file), Ok(Some(Level::Debug)));
        assert_eq!(selected(&log), "debug");

        // Back to the default: the file is gone.
        log.override_level(None).await.unwrap();
        assert_eq!((log.level(), log.overridden_level()), (Level::Info, None));
        assert_eq!(stored_level(&log.file), Ok(None));

        // What the user may have edited by hand.
        for content in ["\"WARNING\"", "\"loud\"", "debug"] {
            std::fs::write(&log.file, content).unwrap();
            let expected = (content == "\"WARNING\"").then_some(Level::Warn);
            assert_eq!(
                stored_level(&log.file).ok().flatten(),
                expected,
                "{content}"
            );
        }
        std::fs::remove_dir_all(dir).unwrap();

        assert_eq!(parse_override("default"), Ok(None));
        assert_eq!(parse_override("trace"), Ok(Some(Level::Trace)));
        assert_eq!(parse_override("loud"), Err(UnknownLevel));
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
