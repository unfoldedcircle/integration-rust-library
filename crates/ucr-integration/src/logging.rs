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

use tracing::level_filters::LevelFilter;
use tracing::{Event, Subscriber};
use tracing_subscriber::fmt::format::{Format, Writer};
use tracing_subscriber::fmt::{FmtContext, FormatEvent, FormatFields, MakeWriter};
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::registry::LookupSpan;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{Layer, Registry, reload};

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

    /// The level with the given name, in any case.
    fn named(name: &str) -> Option<Self> {
        match name.to_ascii_lowercase().as_str() {
            "trace" => Some(Self::Trace),
            "debug" => Some(Self::Debug),
            "info" => Some(Self::Info),
            "warn" | "warning" => Some(Self::Warn),
            "error" => Some(Self::Error),
            _ => None,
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
}

/// Sets up the log output of the process, with the level of the environment variable
/// `UC_LOG_LEVEL` (`trace`, `debug`, `info`, `warn` or `error`) or else info.
///
/// The output goes to standard output. If systemd sends it to the journal, as on the Remote,
/// every line starts with the priority of its level (`<3>` for an error, for example) and has
/// no timestamp, since the journal records both. Otherwise a line has the time and the level,
/// in colour if the output is a terminal.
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
            .as_deref()
            .and_then(Level::named)
            .unwrap_or(Level::Info),
    )
}

/// Sets up the log output of the process as [`init`] does, with the given level.
///
/// # Panics
///
/// If the process has a log output already.
pub fn init_with_level(level: Level) -> LogHandle {
    let journal = std::env::var_os(JOURNAL_VARIABLE).is_some_and(|value| !value.is_empty());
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
        assert_eq!(Level::named("trace"), Some(Level::Trace));
        assert_eq!(Level::named("DEBUG"), Some(Level::Debug));
        assert_eq!(Level::named("Info"), Some(Level::Info));
        assert_eq!(Level::named("warn"), Some(Level::Warn));
        assert_eq!(Level::named("warning"), Some(Level::Warn));
        assert_eq!(Level::named("error"), Some(Level::Error));
        assert_eq!(Level::named("verbose"), None);
    }
}
