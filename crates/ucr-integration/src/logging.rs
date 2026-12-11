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

use std::fmt;
use std::io::IsTerminal;
use std::str::FromStr;

use tracing::level_filters::LevelFilter;
use tracing::{Event, Subscriber};
use tracing_subscriber::fmt::format::{Format, Writer};
use tracing_subscriber::fmt::{FmtContext, FormatEvent, FormatFields, MakeWriter};
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::registry::LookupSpan;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{Layer, Registry, reload};

use crate::Text;
use crate::setup::{DropdownField, Field};

/// The environment variable with the log level.
const LEVEL_VARIABLE: &str = "UC_LOG_LEVEL";
/// Set by systemd for a service whose output goes to the journal.
const JOURNAL_VARIABLE: &str = "JOURNAL_STREAM";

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
/// offer the debug level as an option of its setup instead, and set it here.
#[derive(Debug, Clone)]
pub struct LogHandle {
    filter: reload::Handle<LevelFilter, Registry>,
}

impl LogHandle {
    /// Sets the log level from now on.
    pub fn set_level(&self, level: Level) {
        // An error means the subscriber is gone, and with it the output.
        let _ = self.filter.reload(level.filter());
    }

    /// The current log level.
    pub fn level(&self) -> Level {
        let filter = self.filter.clone_current().unwrap_or(LevelFilter::OFF);
        [Level::Trace, Level::Debug, Level::Info, Level::Warn]
            .into_iter()
            .find(|level| level.filter() == filter)
            .unwrap_or(Level::Error)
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
    /// The level is that of the running driver. To have it after a restart, store it with
    /// the configuration of the driver and start with [`init_with_level`].
    pub fn level_field(&self, id: impl Into<String>, label: impl Into<Text>) -> DropdownField {
        let levels = [
            Level::Error,
            Level::Warn,
            Level::Info,
            Level::Debug,
            Level::Trace,
        ];
        let items = levels.map(|level| (level.name(), level.name()));
        Field::dropdown(id, label, items).selected(self.level().name())
    }
}

/// Sets up the log output of the process, with the level of the environment variable
/// `UC_LOG_LEVEL` (`trace`, `debug`, `info`, `warn` or `error`) or else info.
///
/// The output goes to standard output. If systemd sends it to the journal, as on the Remote,
/// every line starts with the priority of its level (`<3>` for an error, for example) and has
/// no timestamp, since the journal records both. Otherwise a line has the time and the level,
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

/// Sets up the log output of the process as [`init`] does, with the given level.
///
/// # Panics
///
/// If the process has a log output already.
pub fn init_with_level(level: Level) -> LogHandle {
    let journal_stream = std::env::var(JOURNAL_VARIABLE).ok();
    let journal_stream = journal_stream.filter(|stream| !stream.is_empty());
    #[cfg(feature = "journald")]
    if let Some(journal) = journal_stream.as_deref().and_then(journald::layer) {
        let (filter, handle) = reload::Layer::new(level.filter());
        Registry::default().with(filter).with(journal).init();
        return LogHandle { filter: handle };
    }
    let journal = journal_stream.is_some();
    let colours = !journal && std::io::stdout().is_terminal();
    let (subscriber, handle) = subscriber(level, journal, colours, std::io::stdout);
    // Also takes the records of the `log` facade.
    subscriber.init();
    handle
}

/// The log output: a level that can be changed, and lines in the format for the journal or for
/// a terminal.
fn subscriber<W>(
    level: Level,
    journal: bool,
    colours: bool,
    writer: W,
) -> (impl Subscriber + Send + Sync + 'static, LogHandle)
where
    W: for<'a> MakeWriter<'a> + Send + Sync + 'static,
{
    let (filter, handle) = reload::Layer::new(level.filter());
    let lines = tracing_subscriber::fmt::layer().with_writer(writer);
    let lines = if journal {
        let format = Format::default().without_time().with_level(false);
        lines.with_ansi(false).event_format(Journal(format)).boxed()
    } else {
        lines.with_ansi(colours).boxed()
    };
    let subscriber = Registry::default().with(filter).with(lines);
    (subscriber, LogHandle { filter: handle })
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
        // The priorities of the lines with a prefix: info is not a notice.
        Some(layer.with_priority_mappings(PriorityMappings {
            error: Priority::Error,
            warn: Priority::Warning,
            info: Priority::Informational,
            debug: Priority::Debug,
            trace: Priority::Debug,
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
/// line in front.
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
        // The priorities of syslog: 3 error, 4 warning, 6 informational, 7 debug.
        let priority = match *event.metadata().level() {
            tracing::Level::ERROR => "<3>",
            tracing::Level::WARN => "<4>",
            tracing::Level::INFO => "<6>",
            tracing::Level::DEBUG | tracing::Level::TRACE => "<7>",
        };
        writer.write_str(priority)?;
        self.0.format_event(ctx, writer, event)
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
        let (subscriber, handle) = subscriber(level, journal, false, output.clone());
        tracing::subscriber::with_default(subscriber, || log(&handle));
        output.lines()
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
        assert_eq!(prefixes, ["<3>", "<4>", "<6>", "<7>", "<7>"]);
        assert!(lines[0].ends_with("an error"), "{}", lines[0]);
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
        assert!(line.starts_with("<6>conn{id=7}: "), "{line}");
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
