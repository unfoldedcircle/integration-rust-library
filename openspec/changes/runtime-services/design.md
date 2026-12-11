# Design

## Context

Current State Analysis, measured at commit `e6ffcde` (`feat/setup-flow`):

- `IntegrationBuilder::bind` takes the address from `listen`, or else all IPv4 interfaces with
  the port of the metadata or 9090 (`integration.rs`, `bind`). Nothing reads the environment.
- Message tracing is set with `message_tracing` only (`integration.rs`).
- `run_until` takes the shutdown signal from the caller; examples use `tokio::signal::ctrl_c`
  through the development dependency features.
- The library logs through `tracing` and installs no subscriber (ADR 0004); tests and examples
  use `tracing-subscriber` as a development dependency (`Cargo.toml`).
- The crates have no feature flags. 138 unit tests, 63 end-to-end tests.

Outside the repository: a driver installed on the Remote gets `UC_INTEGRATION_INTERFACE`,
`UC_INTEGRATION_HTTP_PORT`, `UC_CONFIG_HOME` and `UC_DATA_HOME`, may write only below the two
directories, and its standard output goes to the journal. The Node.js and Python libraries also
read `UC_DISABLE_MDNS_PUBLISH` and `UC_MDNS_LOCAL_HOSTNAME`; the Home Assistant driver reads
`UC_API_MSG_TRACING` (`all`, `in`, `out`).

## Goals / Non-Goals

**Goals:**

- A driver written against the examples runs unchanged on a developer's machine and installed
  on a Remote.
- Each service is optional: a driver that brings its own logging or storage uses none of it.

**Non-Goals:**

- Schema migration in the configuration store: serde attributes cover added fields; a driver
  that needs more reads the old file itself.
- The native journal protocol (`tracing-journald`): the priority prefix on standard output is
  what the Remote's service definition expects.
- TLS.

## Decisions

### Public API

```rust
impl IntegrationBuilder { pub fn mdns(self, publish: bool) -> Self; }
impl Integration { pub async fn run_until_shutdown(self) -> Result<(), Error>; }   // SIGINT, SIGTERM

// ucr_integration::config
pub fn config_dir() -> PathBuf;                     // UC_CONFIG_HOME, or the current directory
pub fn data_dir() -> PathBuf;                       // UC_DATA_HOME, or config_dir()
pub struct ConfigStore<T> { /* path */ }
impl<T: Serialize + DeserializeOwned + Send + 'static> ConfigStore<T> {
    pub fn new(file_name: impl AsRef<Path>) -> Self;          // in config_dir()
    pub fn at(path: impl Into<PathBuf>) -> Self;
    pub fn path(&self) -> &Path;
    pub async fn load(&self) -> Result<Option<T>, ConfigError>;
    pub async fn store(&self, value: &T) -> Result<(), ConfigError>;
    pub async fn remove(&self) -> Result<(), ConfigError>;
}
#[non_exhaustive] pub enum ConfigError { Io { path, source }, Format { path, source } }

// ucr_integration::logging   (feature `logging`)
pub fn init() -> LogHandle;                          // level from UC_LOG_LEVEL, or info
pub fn init_with_level(level: Level) -> LogHandle;
pub struct LogHandle;  impl LogHandle { pub fn set_level(&self, level: Level); pub fn level(&self) -> Level; }
#[non_exhaustive] pub enum Level { Trace, Debug, Info, Warn, Error }
```

```rust
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let log = ucr_integration::logging::init();
    let store = ConfigStore::<Config>::new("config.json");
    let config = store.load().await?.unwrap_or_default();
    let integration = Integration::builder(metadata).setup(setup).bind().await?;
    integration.run_until_shutdown().await?;
    Ok(())
}
```

Additive, except that `bind` now reads the environment (see the proposal).

### Environment

One private function reads all variables through a lookup closure, so that the ranking is
unit-tested without touching the process environment (which is shared by the tests of a
binary). Settings made in code are kept as `Option`s in the builder; the environment fills what
is `None`. `Error::InvalidEnvironment { name, value }` reports a value that cannot be used.

The environment decides the address only when `listen` was not called. The alternative, the
environment always winning as in the existing libraries, would make `listen(([127, 0, 0, 1], 0))`
in a test depend on the environment of the machine.

### Configuration store

`store` serializes to pretty JSON, writes `<file>.tmp` in the same directory, syncs it, renames
it over the file and syncs the directory, all in `spawn_blocking`. A rename within a directory
is atomic on the file systems of the Remote, so a reader sees the old or the new file. `load`
maps a missing file to `None`. The store is a path and a type: no cache, no lock; a driver
that stores from several tasks serializes its stores itself (the store documents it).

### mDNS

`mdns-sd` behind the feature `mdns`: a daemon thread per driver, started in `run_until` once the
listener serves and shut down with it. The host name is `UC_MDNS_LOCAL_HOSTNAME` or else derived
from the driver id; addresses are the ones of the machine (`enable_addr_auto`). Registration
failures are logged at warn level. Alternative considered: `zeroconf` (Avahi/Bonjour bindings,
as an option in the Home Assistant driver; rejected: needs system libraries and `unsafe`
bindings, and the Remote does not run Avahi for custom drivers).

### Logging

`tracing-subscriber` behind the feature `logging`: a `fmt` layer with a `reload`able level
filter. Under the journal the event formatter writes the priority prefix and then the event
without time, level and colours; otherwise the default format. `init` also routes `log` records
(the `tracing-log` feature of `tracing-subscriber`). `init` is for binaries: it panics if a
global subscriber is set already, like `tracing_subscriber::fmt::init`.

### Bounds

| Bound | Default | When exceeded |
|---|---|---|
| Configuration file | written as a whole per `store` | — (size is the driver's) |

## Risks / Trade-offs

Failure Mode Analysis (files written to the config directory, task lifecycle and shutdown):

- [Power loss during `store`] → the rename is the commit; before it the old file is intact, a
  leftover `.tmp` file is overwritten by the next `store`.
- [Two tasks store at once] → both write the same `.tmp` name; the file ends up as one of the
  two values or a store fails. Documented; a driver keeps one owner of its configuration.
- [The configuration directory is read-only or missing] → `ConfigError::Io` with the path;
  `store` creates the directory if it is missing.
- [A secret in the configuration is logged] → the store logs paths only.
- [mDNS daemon cannot start] → warning; the driver serves Remotes.
- [SIGTERM during a setup or command] → `run_until_shutdown` ends `run_until`; connections are
  closed with 1001 (ws-server-core).
- [A multi-line log message under the journal] → only its first line has the prefix; later
  lines get the default priority. Messages of the library are single lines.

## Migration Plan

Examples switch from `tracing_subscriber::fmt().init()` and `ctrl_c` to `logging::init()` and
`run_until_shutdown`. Verification target: unit tests (environment ranking, store with a
temporary directory, TXT record, journal format through a capturing writer); an end-to-end test
of the mDNS advertisement that is ignored by default because it needs multicast networking;
`run_until_shutdown` cannot be tested without sending signals to the test process, so the signal
handling is verified by hand with an example. Feature flags: default, none, all.

## Open Questions

None.
