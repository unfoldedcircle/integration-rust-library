//! The entry point of a driver.

use std::fmt;
use std::future::Future;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use tokio::net::TcpListener;
use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::JoinHandle;
use tokio_util::sync::{CancellationToken, DropGuard};
use tracing::{error, warn};

use crate::device::{DeviceHandle, Use};
use crate::discovery::{Discovery, MdnsProvider};
use crate::engine::core::{Core, Input, Instance};
use crate::engine::{self, COMMAND_QUEUE, Command};
use crate::entity::worker::Lane;
use crate::entity::{self, CommandHandler, Entity, EntityHandle, EntityKind};
use crate::entity::{MediaPlayer, VoiceAssistant};
use crate::env::Environment;
use crate::media::MediaBrowser;
use crate::setup::{self, ErasedFlow, SetupFlow};
use crate::transport::{self, Config, Listener, Security};
use crate::voice::VoiceHandler;
use crate::{DeviceState, DriverMetadata, Error, MessageTracing};

/// The port a driver listens on if neither an address nor the metadata names one.
const DEFAULT_PORT: u16 = 9090;
/// The longest heartbeat interval or timeout: far beyond any use, and safe to add to an instant.
const MAX_DURATION: Duration = Duration::from_secs(24 * 60 * 60);

/// A driver: the WebSocket server that Remotes connect to.
///
/// Create it with [`Integration::builder`], take the [`IntegrationHandle`]s the driver needs,
/// then call [`run`](Self::run) or [`run_until`](Self::run_until).
///
/// ```no_run
/// use ucr_integration::{DeviceState, DriverMetadata, Integration};
///
/// # async fn example() -> Result<(), ucr_integration::Error> {
/// let metadata = DriverMetadata::new("example", "Example", "1.0.0")?;
/// let integration = Integration::builder(metadata).bind().await?;
///
/// let handle = integration.handle();
/// tokio::spawn(async move {
///     // Connect to the device, then tell the Remotes.
///     handle.set_device_state(DeviceState::Connected).await
/// });
///
/// integration.run().await
/// # }
/// ```
pub struct Integration {
    listeners: Vec<Listener>,
    local_addr: SocketAddr,
    /// The address of the listener for secure WebSocket.
    #[cfg(feature = "tls")]
    tls_local_addr: Option<SocketAddr>,
    config: Arc<Config>,
    command_timeout: Duration,
    discovery: Discovery,
    commands: mpsc::Sender<Command>,
    /// The engine runs from `bind` on, so that handles work before the driver serves Remotes.
    engine: JoinHandle<()>,
    stop: CancellationToken,
    /// Stops the engine if the integration is dropped without having run.
    _stop_on_drop: DropGuard,
    /// What is needed to advertise the driver with mDNS, if it is to be advertised.
    #[cfg(feature = "mdns")]
    advertise: Option<Advertise>,
    #[cfg(feature = "artwork")]
    artwork: crate::artwork::ArtworkStore,
}

/// What is advertised with mDNS.
#[cfg(feature = "mdns")]
struct Advertise {
    metadata: Arc<DriverMetadata>,
    secure: crate::mdns::Secure,
    hostname: Option<String>,
}

impl Integration {
    /// Starts to configure a driver with the given metadata.
    pub fn builder(metadata: DriverMetadata) -> IntegrationBuilder {
        IntegrationBuilder {
            metadata,
            listen: None,
            #[cfg(feature = "tls")]
            tls: None,
            #[cfg(feature = "tls")]
            tls_only: false,
            tracing: None,
            mdns: None,
            discovery: None,
            setup: None,
            intro_fields: Vec::new(),
            setup_timeout: None,
            command_timeout: Duration::from_secs(10),
            #[cfg(feature = "artwork")]
            artwork: crate::artwork::ArtworkConfig::default(),
            config: Config {
                token: None,
                ping_interval: Duration::from_secs(20),
                idle_timeout: Duration::from_secs(40),
                max_message_size: 256 * 1024,
                max_connections: 10,
                tracing: MessageTracing::Off,
                #[cfg(feature = "artwork")]
                artwork: Arc::new(transport::Serving::detached()),
            },
        }
    }

    /// A handle to act on the running driver. Handles are cheap to clone and can be used from
    /// any task, also before the driver runs.
    pub fn handle(&self) -> IntegrationHandle {
        let handle = IntegrationHandle::new(
            self.commands.clone(),
            self.command_timeout,
            self.discovery.clone(),
        );
        #[cfg(feature = "artwork")]
        let handle = handle.with_artwork(self.artwork.clone());
        handle
    }

    /// The address the driver listens on. If it was configured with port 0, this is the port the
    /// operating system chose.
    ///
    /// A driver that serves secure WebSocket only (`listen_tls_only` of the builder, feature
    /// `tls`) listens on this address for it.
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// The address the driver listens on for secure WebSocket, or `None` if it does not serve
    /// it. If it was configured with port 0, this is the port the operating system chose.
    #[cfg(feature = "tls")]
    pub fn tls_local_addr(&self) -> Option<SocketAddr> {
        self.tls_local_addr
    }

    /// Serves Remotes until the task is cancelled.
    ///
    /// # Errors
    ///
    /// [`Error::Stopped`] if the driver stopped by itself because of an internal failure.
    pub async fn run(self) -> Result<(), Error> {
        self.run_until(std::future::pending()).await
    }

    /// Serves Remotes until the process is asked to end, with Ctrl-C or, on Unix, with the
    /// signal SIGTERM, which is how the Remote stops a driver. Then shuts down as
    /// [`run_until`](Self::run_until) does. A second Ctrl-C or SIGTERM while the driver shuts
    /// down, also in the code of the driver after this call, ends the process at once.
    ///
    /// The signals are caught from this call on. A driver with a long start, which loads its
    /// configuration or connects its devices before this call, creates a [`ShutdownSignal`] first
    /// in `main` and runs with `run_until(signal)`: a signal during the start then ends the
    /// driver cleanly too.
    ///
    /// # Errors
    ///
    /// [`Error::Stopped`] if the driver stopped by itself because of an internal failure.
    pub async fn run_until_shutdown(self) -> Result<(), Error> {
        self.run_until(ShutdownSignal::new()).await
    }

    /// Serves Remotes until `shutdown` completes, then shuts down: no new connection is
    /// accepted, and the open ones are closed with WebSocket close code 1001. Connections that
    /// are not closed after 5 seconds are dropped.
    ///
    /// ```no_run
    /// # async fn example(integration: ucr_integration::Integration) -> Result<(), ucr_integration::Error> {
    /// integration
    ///     .run_until(async {
    ///         tokio::signal::ctrl_c().await.ok();
    ///     })
    ///     .await
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// [`Error::Stopped`] if the driver stopped by itself because of an internal failure.
    pub async fn run_until(self, shutdown: impl Future<Output = ()> + Send) -> Result<(), Error> {
        // `self._stop_on_drop` stops the tasks also when this future is dropped.
        let stop = self.stop;
        let mut engine = self.engine;
        #[cfg(feature = "mdns")]
        let advertisement = self.advertise.and_then(|advertise| {
            let token = self.config.token.is_some();
            let hostname = advertise.hostname.as_deref();
            let port = self.local_addr.port();
            crate::mdns::publish(&advertise.metadata, port, advertise.secure, token, hostname)
        });
        let mut server = tokio::spawn(transport::serve(
            self.listeners,
            self.config,
            self.commands,
            stop.clone(),
        ));

        // Neither task ends before it is told to, unless it failed.
        let engine_failed = tokio::select! {
            () = shutdown => None,
            ended = &mut engine => {
                log_end("engine", ended);
                Some(true)
            }
            ended = &mut server => {
                log_end("server", ended);
                Some(false)
            }
        };
        stop.cancel();
        #[cfg(feature = "mdns")]
        if let Some(advertisement) = advertisement {
            // Waits for the network for a moment; a failure means the runtime is ending.
            let _ = tokio::task::spawn_blocking(|| advertisement.withdraw()).await;
        }
        match engine_failed {
            None => {
                let (engine, server) = tokio::join!(engine, server);
                let failed = engine.is_err() || server.is_err();
                if let Err(error) = engine {
                    log_end::<()>("engine", Err(error));
                }
                if let Err(error) = server {
                    log_end::<()>("server", Err(error));
                }
                if failed {
                    return Err(Error::Stopped);
                }
                Ok(())
            }
            // Let the task that still runs close what it holds; a panic while it does is
            // logged as well.
            Some(true) => {
                if let Err(error) = server.await {
                    log_end::<()>("server", Err(error));
                }
                Err(Error::Stopped)
            }
            Some(false) => {
                if let Err(error) = engine.await {
                    log_end::<()>("engine", Err(error));
                }
                Err(Error::Stopped)
            }
        }
    }
}

/// Logs why a task of the driver ended before it was told to. The panic hook has printed the
/// message of a panic already; this says which task it was.
fn log_end<T>(task: &'static str, ended: Result<T, tokio::task::JoinError>) {
    match ended {
        Ok(_) => error!(task, "a task of the driver ended unexpectedly"),
        Err(error) if error.is_panic() => error!(task, "a task of the driver panicked"),
        Err(error) => error!(task, %error, "a task of the driver was cancelled"),
    }
}

impl fmt::Debug for Integration {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Integration")
            .field("local_addr", &self.local_addr)
            .finish_non_exhaustive()
    }
}

/// Configures a driver. Created by [`Integration::builder`].
pub struct IntegrationBuilder {
    metadata: DriverMetadata,
    // `None`: the environment decides, or else the default.
    listen: Option<SocketAddr>,
    #[cfg(feature = "tls")]
    tls: Option<(SocketAddr, crate::TlsConfig)>,
    #[cfg(feature = "tls")]
    tls_only: bool,
    tracing: Option<MessageTracing>,
    mdns: Option<bool>,
    // `None`: the providers of the library.
    discovery: Option<Arc<dyn MdnsProvider>>,
    setup: Option<ErasedFlow>,
    // The ids of the fields the flow reads from the intro page.
    intro_fields: Vec<String>,
    setup_timeout: Option<Duration>,
    command_timeout: Duration,
    #[cfg(feature = "artwork")]
    artwork: crate::artwork::ArtworkConfig,
    config: Config,
}

impl IntegrationBuilder {
    /// Sets the address to listen on.
    ///
    /// The default is all IPv4 interfaces, on the port of the driver metadata or else on port
    /// 9090. Port 0 lets the operating system choose a free port, see
    /// [`Integration::local_addr`].
    #[must_use]
    pub fn listen(mut self, addr: impl Into<SocketAddr>) -> Self {
        self.listen = Some(addr.into());
        self
    }

    /// Serves secure WebSocket (`wss`) on `addr`, next to plain WebSocket on the address of
    /// [`listen`](Self::listen). Port 0 lets the operating system choose a free port, see
    /// [`Integration::tls_local_addr`].
    ///
    /// The mDNS advertisement names the secure port, so a Remote that finds the driver can
    /// use it. The Remote has to trust the certificate. See [`TlsConfig`](crate::TlsConfig)
    /// for an example.
    #[cfg(feature = "tls")]
    #[must_use]
    pub fn listen_tls(
        mut self,
        addr: impl Into<SocketAddr>,
        tls: impl Into<crate::TlsConfig>,
    ) -> Self {
        self.tls = Some((addr.into(), tls.into()));
        self.tls_only = false;
        self
    }

    /// Serves secure WebSocket (`wss`) on `addr` and no plain WebSocket at all: the address of
    /// [`listen`](Self::listen) and the environment variables for it are not used. See
    /// [`listen_tls`](Self::listen_tls).
    #[cfg(feature = "tls")]
    #[must_use]
    pub fn listen_tls_only(
        mut self,
        addr: impl Into<SocketAddr>,
        tls: impl Into<crate::TlsConfig>,
    ) -> Self {
        self.tls = Some((addr.into(), tls.into()));
        self.tls_only = true;
        self
    }

    /// Requires Remotes to authenticate with this token.
    ///
    /// A Remote may send the token in the `auth-token` header of the connection request or in
    /// an `auth` message; the driver accepts both. Without a token every Remote that can reach
    /// the driver may use it, which is what a driver installed on the Remote does.
    #[must_use]
    pub fn auth_token(mut self, token: impl Into<String>) -> Self {
        self.config.token = Some(token.into());
        self
    }

    /// Sets how often a ping is sent to a Remote, and after how long without receiving anything
    /// from it the connection is closed. The defaults are 20 and 40 seconds.
    ///
    /// `timeout` should be at least twice the `interval`, so that one lost pong does not close
    /// the connection. [`bind`](Self::bind) rejects an interval of zero, a timeout shorter
    /// than the interval, and either longer than a day.
    #[must_use]
    pub fn heartbeat(mut self, interval: Duration, timeout: Duration) -> Self {
        self.config.ping_interval = interval;
        self.config.idle_timeout = timeout;
        self
    }

    /// Sets the size of the largest message a Remote may send, in bytes. A connection that
    /// sends a larger one is closed. The default is 256 KiB.
    /// It must be more than 0.
    #[must_use]
    pub fn max_message_size(mut self, bytes: usize) -> Self {
        self.config.max_message_size = bytes;
        self
    }

    /// Sets how many connections may be open at once, those still in their handshake included.
    /// A connection over the limit is closed at once, with a warning in the log. The default is
    /// 10: a driver usually has one connection per Remote, so many more mean that something is
    /// wrong, and refusing them protects the connections that work.
    /// It must be more than 0.
    #[must_use]
    pub fn max_connections(mut self, connections: usize) -> Self {
        self.config.max_connections = connections;
        self
    }

    /// Sets which messages are logged. The default is [`MessageTracing::Off`].
    ///
    /// Traced messages are logged at debug level on the target `ucr_integration::msg`. In them
    /// `***` replaces the values of `token`, `access_token`, `refresh_token`, `password`, `pin`,
    /// `client_secret` and `header_value`, the values of `cookies`, everything the user
    /// entered during setup, and the values of the text, text area and password fields of a
    /// setup page. Strings longer than 256 characters are replaced by their length.
    #[must_use]
    pub fn message_tracing(mut self, tracing: MessageTracing) -> Self {
        self.tracing = Some(tracing);
        self
    }

    /// Sets whether the driver advertises itself with mDNS while it runs, so that Remotes in
    /// the local network find it. It does by default, unless the environment variable
    /// `UC_DISABLE_MDNS_PUBLISH` is `true`, as it is for a driver that runs on the Remote.
    ///
    /// Without the feature `mdns` of the library a driver is never advertised.
    #[must_use]
    pub fn mdns(mut self, advertise: bool) -> Self {
        self.mdns = Some(advertise);
        self
    }

    /// Sets what does mDNS discovery for the driver, see [`discovery`](crate::discovery).
    /// The default is the avahi daemon of the machine through `avahi-browse` and, where that
    /// does not work, mDNS in the process (feature `mdns`).
    #[must_use]
    pub fn mdns_discovery(mut self, provider: impl MdnsProvider) -> Self {
        self.discovery = Some(Arc::new(provider));
        self
    }

    /// Sets the setup flow of the driver: what happens when a user sets the driver up in a
    /// Remote. See [`SetupFlow`].
    ///
    /// Without a flow a setup completes at once, which suits a driver that needs no
    /// configuration. The Remote starts a flow only for a driver whose metadata has an intro
    /// page, `setup_data_schema` in `driver.json`, which the Remote reads when it installs the
    /// driver: without one the driver has no setup, as the Integration API defines, and the
    /// flow is not used. [`bind`](Self::bind) logs a warning then, and one for each field the
    /// flow reads that the intro page lacks ([`SetupFlow::intro_fields`]).
    ///
    /// ```no_run
    /// use ucr_integration::setup::{SetupContext, SetupError};
    /// use ucr_integration::{DriverMetadata, Integration};
    ///
    /// async fn setup(ctx: SetupContext) -> Result<(), SetupError> {
    ///     let address = ctx.values().text("address")?;
    ///     // Connect to the device at the address, store the configuration, add the entities.
    ///     Ok(())
    /// }
    ///
    /// # async fn example(metadata: DriverMetadata) -> Result<(), ucr_integration::Error> {
    /// let integration = Integration::builder(metadata).setup(setup).bind().await?;
    /// # Ok(())
    /// # }
    /// ```
    #[must_use]
    pub fn setup(mut self, flow: impl SetupFlow) -> Self {
        self.intro_fields = flow.intro_fields();
        self.setup = Some(setup::erase(flow));
        self
    }

    /// Sets how long a setup may take. By default there is no limit: the UI of the Remote has
    /// its own, which depends on the power supply, and aborts the setup. A setup that takes
    /// longer ends with the error `TIMEOUT` at the Remote, and its flow is ended as on an
    /// abort. Zero means no limit. The environment variable `UC_SETUP_TIMEOUT`, in seconds,
    /// overrides it.
    #[must_use]
    pub fn setup_timeout(mut self, timeout: Duration) -> Self {
        self.setup_timeout = Some(timeout);
        self
    }

    /// Sets how long a command may take from its arrival, the time it waits behind other
    /// commands of its device included. A command that takes longer is answered as timed out:
    /// its [`CommandHandler`] call is dropped, or not made if the time ran out while it waited.
    /// The default is 10 seconds. It must be more than 0.
    #[must_use]
    pub fn command_timeout(mut self, timeout: Duration) -> Self {
        self.command_timeout = timeout;
        self
    }

    /// Sets how artwork is cached and how Remotes get it. Without it the defaults of
    /// [`ArtworkConfig`](crate::artwork::ArtworkConfig) apply. Needs the feature `artwork`.
    ///
    /// ```no_run
    /// use ucr_integration::artwork::ArtworkConfig;
    /// use ucr_integration::{DriverMetadata, Integration};
    ///
    /// # async fn example(metadata: DriverMetadata) -> Result<(), ucr_integration::Error> {
    /// let integration = Integration::builder(metadata)
    ///     .artwork(ArtworkConfig::new().cache_size_mb(20))
    ///     .bind()
    ///     .await?;
    /// # Ok(())
    /// # }
    /// ```
    #[cfg(feature = "artwork")]
    #[must_use]
    pub fn artwork(mut self, config: crate::artwork::ArtworkConfig) -> Self {
        self.artwork = config;
        self
    }

    /// Starts to listen. Remotes are served once the returned [`Integration`] runs; handles
    /// work from now on, so entities can be added before the first Remote connects.
    ///
    /// What was not set in code is taken from the environment, which is how the Remote
    /// configures a driver it runs. `UC_SETUP_TIMEOUT` and the variables of artwork are the
    /// exception: they override the value of the code.
    ///
    /// | Variable | Setting |
    /// |---|---|
    /// | `UC_INTEGRATION_INTERFACE` | the address to listen on, instead of all IPv4 interfaces |
    /// | `UC_INTEGRATION_HTTP_PORT` | the port, instead of the one of the metadata or 9090 |
    /// | `UC_API_MSG_TRACING` | message tracing: `in`, `out` or `all` |
    /// | `UC_DISABLE_MDNS_PUBLISH` | `true`: no mDNS advertisement |
    /// | `UC_MDNS_LOCAL_HOSTNAME` | the host name of the mDNS advertisement |
    /// | `UC_SETUP_TIMEOUT` | how long a setup may take, in seconds; `0` for no limit; overrides [`setup_timeout`](IntegrationBuilder::setup_timeout) |
    /// | `UC_ARTWORK_CACHE_SIZE_MB` | feature `artwork`: the most the artwork cache may take, in units of 1,000,000 bytes; `0` keeps 8 MiB in memory; overrides `ArtworkConfig::cache_size_mb` |
    /// | `UC_ARTWORK_BASE_URL` | feature `artwork`: the start of the artwork URLs, such as `http://192.0.2.10:8080`; overrides `ArtworkConfig::base_url` |
    ///
    /// # Errors
    ///
    /// [`Error::Bind`] if an address cannot be listened on, [`Error::InvalidEnvironment`] if
    /// one of the variables has a value that cannot be used, [`Error::InvalidSetting`] if a
    /// setting cannot be used, such as a heartbeat interval of zero, [`Error::InvalidMetadata`]
    /// if the metadata breaks a rule of the Integration API, such as an empty or too long
    /// version, a text longer than allowed, or a release date that is not `YYYY-MM-DD`.
    pub async fn bind(self) -> Result<Integration, Error> {
        let environment = Environment::of_process()?;
        self.bind_in(environment).await
    }

    /// The address to listen on, message tracing, and whether to advertise with mDNS: from
    /// the settings in code, or else the environment, or else the defaults.
    fn resolve(&self, environment: &Environment) -> (SocketAddr, MessageTracing, bool) {
        let addr = self.listen.unwrap_or_else(|| {
            let address = environment.address.unwrap_or([0, 0, 0, 0].into());
            let port = environment.port.or(self.metadata.port());
            SocketAddr::new(address, port.unwrap_or(DEFAULT_PORT))
        });
        let tracing = self.tracing.or(environment.tracing).unwrap_or_default();
        let mdns = self.mdns.unwrap_or(!environment.mdns_disabled);
        (addr, tracing, mdns)
    }

    /// The setup timeout, `None` for no limit: from the environment, or else the code, or else
    /// none.
    fn resolve_setup_timeout(&self, environment: &Environment) -> Option<Duration> {
        let timeout = environment.setup_timeout.or(self.setup_timeout);
        timeout.filter(|timeout| !timeout.is_zero())
    }

    /// Rejects settings that would fail later, in every connection.
    fn check_settings(&self) -> Result<(), Error> {
        self.metadata.check()?;
        let config = &self.config;
        let invalid = |problem: &str| Err(Error::InvalidSetting(problem.to_owned()));
        if config.ping_interval.is_zero() || config.ping_interval > MAX_DURATION {
            return invalid("the heartbeat interval must be more than 0 and at most a day");
        }
        if config.idle_timeout < config.ping_interval || config.idle_timeout > MAX_DURATION {
            return invalid(
                "the heartbeat timeout must be at least the interval and at most a day",
            );
        }
        if config.max_message_size == 0 {
            return invalid("the largest message size must be more than 0");
        }
        if config.max_connections == 0 {
            return invalid("the largest number of connections must be more than 0");
        }
        if self.command_timeout.is_zero() {
            return invalid("the command timeout must be more than 0");
        }
        Ok(())
    }

    async fn bind_in(mut self, environment: Environment) -> Result<Integration, Error> {
        self.check_settings()?;
        #[cfg(feature = "artwork")]
        let (artwork, artwork_base) = self.artwork.clone().resolve(
            environment.artwork_cache_size_mb,
            environment.artwork_base_url.clone(),
        )?;
        let (addr, tracing, mdns) = self.resolve(&environment);
        self.config.tracing = tracing;
        let setup_timeout = self.resolve_setup_timeout(&environment);
        let mut listeners = Vec::with_capacity(2);
        #[cfg(feature = "tls")]
        let tls_local_addr = match self.tls {
            Some((addr, tls)) => {
                let (socket, bound) = listen(addr).await?;
                let security = Security::Tls(tls.acceptor);
                listeners.push(Listener { socket, security });
                Some(bound)
            }
            None => None,
        };
        // The address of the secure listener if it is the only one.
        #[cfg(feature = "tls")]
        let secure_only = tls_local_addr.filter(|_| self.tls_only);
        #[cfg(not(feature = "tls"))]
        let secure_only = None;
        let local_addr = match secure_only {
            Some(secure) => secure,
            None => {
                let (socket, bound) = listen(addr).await?;
                let security = Security::Plain;
                listeners.push(Listener { socket, security });
                bound
            }
        };

        let (commands, commands_rx) = mpsc::channel(COMMAND_QUEUE);
        // The Remote starts a setup flow only for a driver with an intro page.
        if self.setup.is_some() {
            match self.metadata.setup_field_ids() {
                None => {
                    warn!(
                        "the setup flow is not used: the driver metadata has no intro page \
                         (setup_data_schema), so the Remote sets the driver up without a setup"
                    );
                    self.setup = None;
                }
                Some(ids) => {
                    let missing = self
                        .intro_fields
                        .iter()
                        .filter(|id| !ids.iter().any(|i| i == *id));
                    for field in missing {
                        warn!(
                            field,
                            "the intro page (setup_data_schema) lacks a field the setup flow \
                             reads"
                        );
                    }
                }
            }
        }
        let metadata = Arc::new(self.metadata);
        let mut core = Core::new(metadata.clone(), self.config.token.clone());
        if self.setup.is_some() {
            core = core.with_setup_flow();
        }
        let stop = CancellationToken::new();
        #[cfg(feature = "artwork")]
        let artwork = {
            if let Some(base) = &artwork_base {
                tracing::info!(base, "artwork URLs start with the base that is set");
            }
            let store = crate::artwork::ArtworkStore::new(artwork, stop.clone());
            self.config.artwork = Arc::new(transport::Serving::new(store.clone(), artwork_base));
            store
        };
        let discovery = match self.discovery {
            Some(provider) => Discovery::new(vec![provider]),
            None => Discovery::standard(),
        };
        let engine = tokio::spawn(engine::run(
            core,
            commands_rx,
            commands.downgrade(),
            self.setup.map(|flow| (flow, setup_timeout)),
            discovery.clone(),
            self.command_timeout,
            #[cfg(feature = "artwork")]
            artwork.clone(),
            stop.clone(),
        ));
        #[cfg(feature = "mdns")]
        let advertise = mdns.then_some(Advertise {
            metadata,
            #[cfg(feature = "tls")]
            secure: match (tls_local_addr, secure_only) {
                (_, Some(_)) => crate::mdns::Secure::Only,
                (Some(addr), None) => crate::mdns::Secure::Port(addr.port()),
                (None, None) => crate::mdns::Secure::No,
            },
            #[cfg(not(feature = "tls"))]
            secure: crate::mdns::Secure::No,
            hostname: environment.mdns_hostname,
        });
        #[cfg(not(feature = "mdns"))]
        let _ = mdns;
        Ok(Integration {
            listeners,
            local_addr,
            #[cfg(feature = "tls")]
            tls_local_addr,
            config: Arc::new(self.config),
            command_timeout: self.command_timeout,
            discovery,
            commands,
            engine,
            _stop_on_drop: stop.clone().drop_guard(),
            stop,
            #[cfg(feature = "mdns")]
            advertise,
            #[cfg(feature = "artwork")]
            artwork,
        })
    }
}

/// Listens on `addr`. Returns the socket and the address it is bound to.
async fn listen(addr: SocketAddr) -> Result<(TcpListener, SocketAddr), Error> {
    let bind = |source| Error::Bind { addr, source };
    let socket = TcpListener::bind(addr).await.map_err(bind)?;
    let bound = socket.local_addr().map_err(bind)?;
    Ok((socket, bound))
}

/// The request to end the process: Ctrl-C or, on Unix, the signal SIGTERM, which is how the
/// Remote stops a driver. It catches the signals from its creation on, so one that comes while
/// the driver starts is not lost: give it to [`Integration::run_until`], which then shuts down
/// at once. A second Ctrl-C or SIGTERM while the driver shuts down ends the process at once.
///
/// [`Integration::run_until_shutdown`] creates one when it is called. A driver with a long start
/// creates it first in `main`:
///
/// ```no_run
/// use ucr_integration::{DriverMetadata, Integration, ShutdownSignal};
///
/// # async fn example(metadata: DriverMetadata) -> Result<(), ucr_integration::Error> {
/// // Before the configuration is loaded and the devices are started.
/// let signal = ShutdownSignal::new();
/// let integration = Integration::builder(metadata).bind().await?;
/// // Load the configuration, start the devices.
/// integration.run_until(signal).await
/// # }
/// ```
///
/// On Unix, the signals are caught from [`new`](Self::new) on; elsewhere Ctrl-C is caught once
/// the signal is awaited.
pub struct ShutdownSignal(Pin<Box<dyn Future<Output = ()> + Send>>);

impl ShutdownSignal {
    /// Catches Ctrl-C and SIGTERM from now on.
    ///
    /// # Panics
    ///
    /// Outside a Tokio runtime, as the signal handling of Tokio does.
    pub fn new() -> Self {
        let mut requests = EndRequests::new();
        Self(Box::pin(async move {
            requests.next().await;
            tracing::info!("shutting down");
            // For a shutdown that hangs.
            tokio::spawn(async move {
                let code = requests.next().await;
                tracing::warn!("asked again to end: ending at once");
                std::process::exit(code);
            });
        }))
    }
}

impl Default for ShutdownSignal {
    fn default() -> Self {
        Self::new()
    }
}

impl Future for ShutdownSignal {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> std::task::Poll<()> {
        self.0.as_mut().poll(cx)
    }
}

impl fmt::Debug for ShutdownSignal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ShutdownSignal").finish_non_exhaustive()
    }
}

/// The streams of Ctrl-C and, on Unix, SIGTERM, caught from their creation on.
struct EndRequests {
    #[cfg(unix)]
    interrupt: Option<tokio::signal::unix::Signal>,
    #[cfg(unix)]
    terminate: Option<tokio::signal::unix::Signal>,
}

impl EndRequests {
    fn new() -> Self {
        #[cfg(unix)]
        {
            use tokio::signal::unix::{SignalKind, signal};
            let catch = |kind, name: &str| {
                signal(kind)
                    .inspect_err(|error| tracing::warn!(%error, "cannot wait for {name}"))
                    .ok()
            };
            Self {
                interrupt: catch(SignalKind::interrupt(), "Ctrl-C"),
                terminate: catch(SignalKind::terminate(), "SIGTERM"),
            }
        }
        #[cfg(not(unix))]
        Self {}
    }

    /// The next request, with the exit code of a process that the signal ended: 130 or 143.
    async fn next(&mut self) -> i32 {
        #[cfg(unix)]
        {
            async fn recv(signal: Option<&mut tokio::signal::unix::Signal>) {
                match signal {
                    Some(signal) => {
                        signal.recv().await;
                    }
                    None => std::future::pending().await,
                }
            }
            tokio::select! {
                () = recv(self.interrupt.as_mut()) => 130,
                () = recv(self.terminate.as_mut()) => 143,
            }
        }
        #[cfg(not(unix))]
        {
            if let Err(error) = tokio::signal::ctrl_c().await {
                tracing::warn!(%error, "cannot wait for Ctrl-C");
                std::future::pending::<()>().await;
            }
            130
        }
    }
}

impl fmt::Debug for IntegrationBuilder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Not the configuration: it holds the token.
        f.debug_struct("IntegrationBuilder")
            .field("driver_id", &self.metadata.driver_id())
            .field("listen", &self.listen)
            .finish_non_exhaustive()
    }
}

/// Acts on a running driver. Get it from [`Integration::handle`].
#[derive(Clone)]
pub struct IntegrationHandle {
    commands: mpsc::Sender<Command>,
    command_timeout: Duration,
    discovery: Discovery,
    /// `None`: the handle of no running driver.
    #[cfg(feature = "artwork")]
    artwork: Option<crate::artwork::ArtworkStore>,
}

impl IntegrationHandle {
    pub(crate) fn new(
        commands: mpsc::Sender<Command>,
        command_timeout: Duration,
        discovery: Discovery,
    ) -> Self {
        Self {
            commands,
            command_timeout,
            discovery,
            #[cfg(feature = "artwork")]
            artwork: None,
        }
    }

    /// The handle with the artwork store of the driver.
    #[cfg(feature = "artwork")]
    pub(crate) fn with_artwork(mut self, artwork: crate::artwork::ArtworkStore) -> Self {
        self.artwork = Some(artwork);
        self
    }

    /// The artwork store of the driver, which loads, scales and caches images for media
    /// players and media items. See [`artwork`](crate::artwork). Needs the feature `artwork`.
    #[cfg(feature = "artwork")]
    pub fn artwork(&self) -> crate::artwork::ArtworkStore {
        // A handle of no running driver, such as in a setup script, keeps images in memory.
        self.artwork
            .clone()
            .unwrap_or_else(crate::artwork::ArtworkStore::detached)
    }

    /// The queue of the engine.
    pub(crate) fn sender(&self) -> &mpsc::Sender<Command> {
        &self.commands
    }

    /// Discovery, to find the devices of the driver in the local network. See
    /// [`discovery`](crate::discovery).
    pub fn discovery(&self) -> Discovery {
        self.discovery.clone()
    }

    /// Tells the Remotes the state of the driver as a whole.
    ///
    /// The state is `Connected` from the start: a driver that runs can be talked to. Nothing
    /// but this call changes it, the connections of the driver's devices included; those
    /// show in the state of their entities. A Remote may stop talking to a driver that
    /// reports `Error` or `Disconnected`, so set those only when the driver cannot work at
    /// all.
    ///
    /// A change is sent to every connected Remote that is not in standby; setting the
    /// current state again sends nothing.
    ///
    /// # Errors
    ///
    /// [`Error::Stopped`] if the driver is not running anymore.
    pub async fn set_device_state(&self, state: DeviceState) -> Result<(), Error> {
        self.commands
            .send(Command::Input(Input::SetDeviceState(state)))
            .await
            .map_err(|_| Error::Stopped)
    }
}

impl IntegrationHandle {
    /// Adds an entity to the driver. `handler` executes the commands Remotes send for it.
    ///
    /// An entity can be added at any time. Remotes that are connected and support it are told
    /// about the new entity; a Remote that had the entity configured before gets the attributes
    /// set on `entity` at once.
    ///
    /// ```no_run
    /// use ucr_integration::entity::{CommandError, EntityHandle, Switch, SwitchCommand, SwitchState};
    ///
    /// # async fn example(handle: ucr_integration::IntegrationHandle) -> Result<(), ucr_integration::Error> {
    /// let lamp = handle
    ///     .add_entity(
    ///         Switch::entity("switch.desk", "Desk lamp").with_attributes(SwitchState::Off),
    ///         |lamp: EntityHandle<Switch>, command: SwitchCommand| async move {
    ///             // Send the command to the device here.
    ///             let state = match command {
    ///                 SwitchCommand::On => SwitchState::On,
    ///                 SwitchCommand::Off => SwitchState::Off,
    ///                 _ => return Err(CommandError::NotImplemented("only on and off".into())),
    ///             };
    ///             lamp.update(state).await.ok();
    ///             Ok(())
    ///         },
    ///     )
    ///     .await?;
    ///
    /// // Whenever the device reports its state:
    /// lamp.update(SwitchState::On).await?;
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// [`Error::DuplicateEntity`] if an entity with the same id exists,
    /// [`Error::InvalidEntity`] if the id is empty, [`Error::Stopped`] if the driver is not
    /// running anymore.
    pub async fn add_entity<K: EntityKind>(
        &self,
        entity: Entity<K>,
        handler: impl CommandHandler<K>,
    ) -> Result<EntityHandle<K>, Error> {
        // An entity without a device has a lane of its own: its commands wait for no other.
        let lane = Lane::spawn(self.commands.clone(), self.command_timeout);
        entity::add(&self.commands, &lane, None, entity, handler).await
    }

    /// Adds a media player entity whose media a Remote can browse and search. `handler`
    /// executes its commands and, as its [`MediaBrowser`], answers the browse and search
    /// requests.
    ///
    /// A media player without media browsing is added with [`add_entity`](Self::add_entity).
    ///
    /// # Errors
    ///
    /// As [`add_entity`](Self::add_entity).
    pub async fn add_media_player<H>(
        &self,
        entity: Entity<MediaPlayer>,
        handler: H,
    ) -> Result<EntityHandle<MediaPlayer>, Error>
    where
        H: CommandHandler<MediaPlayer> + MediaBrowser,
    {
        let lane = Lane::spawn(self.commands.clone(), self.command_timeout);
        entity::add_media_player(&self.commands, &lane, None, entity, handler).await
    }

    /// Adds a voice assistant entity to the driver. `handler` is called for every voice command
    /// a user speaks into a Remote, see [`VoiceHandler`].
    ///
    /// ```no_run
    /// use ucr_integration::entity::{VoiceAssistant, VoiceAssistantFeature, VoiceAssistantState};
    /// use ucr_integration::voice::{VoiceError, VoiceSession};
    ///
    /// async fn session(mut session: VoiceSession) -> Result<(), VoiceError> {
    ///     while let Some(chunk) = session.next_chunk().await? {
    ///         // Pass the audio on to the assistant.
    ///     }
    ///     session.transcript("turn on the light").await
    /// }
    ///
    /// # async fn example(handle: ucr_integration::IntegrationHandle) -> Result<(), ucr_integration::Error> {
    /// let assistant = VoiceAssistant::entity("voice.assistant", "Assistant")
    ///     .with_features([VoiceAssistantFeature::Transcription])
    ///     .with_attributes(VoiceAssistantState::On);
    /// handle.add_voice_assistant(assistant, session).await?;
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// As [`add_entity`](Self::add_entity).
    pub async fn add_voice_assistant(
        &self,
        entity: Entity<VoiceAssistant>,
        handler: impl VoiceHandler,
    ) -> Result<EntityHandle<VoiceAssistant>, Error> {
        entity::add_voice_assistant(&self.commands, None, entity, handler).await
    }

    /// Adds a device to the driver. Entities are then added to the returned [`DeviceHandle`].
    ///
    /// Use a device when several entities depend on one connection: the library then shows all
    /// of them as unavailable while the device cannot be reached, and tells the driver when a
    /// Remote uses the device. See [`DeviceHandle`].
    ///
    /// # Errors
    ///
    /// [`Error::DuplicateDevice`] if a device with the same id exists, [`Error::Stopped`] if
    /// the driver is not running anymore.
    pub async fn add_device(&self, id: impl Into<String>) -> Result<DeviceHandle, Error> {
        let id = id.into();
        let (wanted, wanted_rx) = watch::channel(Use::default());
        let (reply, result) = oneshot::channel();
        let instance = Instance::next();
        let add = Command::AddDevice {
            id: id.clone(),
            instance,
            wanted,
            reply,
        };
        self.commands.send(add).await.map_err(|_| Error::Stopped)?;
        result.await.map_err(|_| Error::Stopped)??;

        let lane = Lane::spawn(self.commands.clone(), self.command_timeout);
        Ok(DeviceHandle::new(
            &id,
            instance,
            self.commands.clone(),
            lane,
            wanted_rx,
        ))
    }
}

impl fmt::Debug for IntegrationHandle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("IntegrationHandle").finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn builder() -> IntegrationBuilder {
        let metadata = DriverMetadata::new("example", "Example", "1.0.0").unwrap();
        Integration::builder(metadata)
    }

    fn addr(text: &str) -> SocketAddr {
        text.parse().unwrap()
    }

    #[test]
    fn defaults_without_settings_and_environment() {
        let (address, tracing, mdns) = builder().resolve(&Environment::default());
        assert_eq!(address, addr("0.0.0.0:9090"));
        assert_eq!(tracing, MessageTracing::Off);
        assert!(mdns);

        // The port of the metadata.
        let metadata = DriverMetadata::new("example", "Example", "1.0.0")
            .unwrap()
            .with_port(9321);
        let (address, ..) = Integration::builder(metadata).resolve(&Environment::default());
        assert_eq!(address, addr("0.0.0.0:9321"));
    }

    #[test]
    fn settings_that_would_fail_later_are_rejected() {
        let check = |builder: IntegrationBuilder| match builder.check_settings() {
            Err(Error::InvalidSetting(problem)) => problem,
            other => panic!("not rejected: {other:?}"),
        };
        let second = Duration::from_secs(1);
        assert!(check(builder().heartbeat(Duration::ZERO, second)).contains("interval"));
        assert!(check(builder().heartbeat(Duration::MAX, Duration::MAX)).contains("interval"));
        assert!(check(builder().heartbeat(second * 2, second)).contains("timeout"));
        assert!(check(builder().max_message_size(0)).contains("message size"));
        assert!(check(builder().max_connections(0)).contains("connections"));
        assert!(check(builder().command_timeout(Duration::ZERO)).contains("command timeout"));
        assert!(builder().heartbeat(second, second).check_settings().is_ok());
        assert!(builder().check_settings().is_ok());
    }

    #[test]
    fn the_setup_timeout_comes_from_environment_or_code_and_is_none_by_default() {
        let env = |seconds| Environment {
            setup_timeout: Some(Duration::from_secs(seconds)),
            ..Environment::default()
        };
        let timeout =
            |builder: IntegrationBuilder, environment| builder.resolve_setup_timeout(&environment);
        assert_eq!(timeout(builder(), Environment::default()), None);
        assert_eq!(timeout(builder(), env(600)), Some(Duration::from_secs(600)));
        assert_eq!(timeout(builder(), env(0)), None);
        let in_code = || builder().setup_timeout(Duration::from_secs(3600));
        assert_eq!(
            timeout(in_code(), Environment::default()),
            Some(Duration::from_secs(3600))
        );
        assert_eq!(timeout(in_code(), env(600)), Some(Duration::from_secs(600)));
        assert_eq!(timeout(in_code(), env(0)), None);
        let none_in_code = builder().setup_timeout(Duration::ZERO);
        assert_eq!(
            timeout(none_in_code, env(600)),
            Some(Duration::from_secs(600))
        );
    }

    #[test]
    fn the_environment_applies_to_what_is_not_set_in_code() {
        let environment = Environment {
            address: Some([127, 0, 0, 1].into()),
            port: Some(9500),
            tracing: Some(MessageTracing::All),
            mdns_disabled: true,
            ..Environment::default()
        };
        let (address, tracing, mdns) = builder().resolve(&environment);
        assert_eq!(address, addr("127.0.0.1:9500"));
        assert_eq!(tracing, MessageTracing::All);
        assert!(!mdns);

        // The port of the environment ranks above the one of the metadata.
        let metadata = DriverMetadata::new("example", "Example", "1.0.0")
            .unwrap()
            .with_port(9321);
        let port_only = Environment {
            port: Some(9500),
            ..Environment::default()
        };
        let (address, ..) = Integration::builder(metadata).resolve(&port_only);
        assert_eq!(address, addr("0.0.0.0:9500"));

        // Settings in code rank above the environment.
        let in_code = builder()
            .listen(addr("127.0.0.1:1234"))
            .message_tracing(MessageTracing::Incoming)
            .mdns(true);
        let (address, tracing, mdns) = in_code.resolve(&environment);
        assert_eq!(address, addr("127.0.0.1:1234"));
        assert_eq!(tracing, MessageTracing::Incoming);
        assert!(mdns);
        let (.., mdns) = builder().mdns(false).resolve(&Environment::default());
        assert!(!mdns);
    }

    #[tokio::test]
    async fn the_port_of_the_environment_is_listened_on() {
        // A free port: listen on one the system chooses, and take its number.
        let probe = builder().listen(addr("127.0.0.1:0")).mdns(false);
        let port = probe
            .bind_in(Environment::default())
            .await
            .unwrap()
            .local_addr()
            .port();

        let environment = Environment {
            address: Some([127, 0, 0, 1].into()),
            port: Some(port),
            ..Environment::default()
        };
        let integration = builder().mdns(false).bind_in(environment).await.unwrap();
        assert_eq!(
            integration.local_addr(),
            SocketAddr::from(([127, 0, 0, 1], port))
        );
    }
}
