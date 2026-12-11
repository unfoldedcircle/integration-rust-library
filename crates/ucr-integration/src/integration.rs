//! The entry point of a driver.

use std::fmt;
use std::future::Future;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use tokio::net::TcpListener;
use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::JoinHandle;
use tokio_util::sync::{CancellationToken, DropGuard};

use crate::device::DeviceHandle;
use crate::engine::core::{Core, Input};
use crate::engine::{self, COMMAND_QUEUE, Command};
use crate::entity::worker::Lane;
use crate::entity::{self, CommandHandler, Entity, EntityHandle, EntityKind};
use crate::setup::{self, ErasedFlow, SetupFlow};
use crate::transport::{self, Config};
use crate::{DeviceState, DriverMetadata, Error, MessageTracing};

/// The port a driver listens on if neither an address nor the metadata names one.
const DEFAULT_PORT: u16 = 9090;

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
    listener: TcpListener,
    local_addr: SocketAddr,
    config: Arc<Config>,
    command_timeout: Duration,
    commands: mpsc::Sender<Command>,
    /// The engine runs from `bind` on, so that handles work before the driver serves Remotes.
    engine: JoinHandle<()>,
    stop: CancellationToken,
    /// Stops the engine if the integration is dropped without having run.
    _stop_on_drop: DropGuard,
}

impl Integration {
    /// Starts to configure a driver with the given metadata.
    pub fn builder(metadata: DriverMetadata) -> IntegrationBuilder {
        IntegrationBuilder {
            metadata,
            listen: None,
            setup: None,
            command_timeout: Duration::from_secs(10),
            config: Config {
                token: None,
                ping_interval: Duration::from_secs(20),
                idle_timeout: Duration::from_secs(40),
                max_message_size: 256 * 1024,
                tracing: MessageTracing::Off,
            },
        }
    }

    /// A handle to act on the running driver. Handles are cheap to clone and can be used from
    /// any task, also before the driver runs.
    pub fn handle(&self) -> IntegrationHandle {
        IntegrationHandle {
            commands: self.commands.clone(),
            command_timeout: self.command_timeout,
        }
    }

    /// The address the driver listens on. If it was configured with port 0, this is the port the
    /// operating system chose.
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// Serves Remotes until the task is cancelled.
    ///
    /// # Errors
    ///
    /// [`Error::Stopped`] if the driver stopped by itself because of an internal failure.
    pub async fn run(self) -> Result<(), Error> {
        self.run_until(std::future::pending()).await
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
        let mut server = tokio::spawn(transport::serve(
            self.listener,
            self.config,
            self.commands,
            stop.clone(),
        ));

        // Neither task ends before it is told to, unless it failed.
        let engine_failed = tokio::select! {
            () = shutdown => None,
            _ = &mut engine => Some(true),
            _ = &mut server => Some(false),
        };
        stop.cancel();
        match engine_failed {
            None => {
                let (engine, server) = tokio::join!(engine, server);
                if engine.is_err() || server.is_err() {
                    return Err(Error::Stopped);
                }
                Ok(())
            }
            // Let the task that still runs close what it holds.
            Some(true) => {
                let _ = server.await;
                Err(Error::Stopped)
            }
            Some(false) => {
                let _ = engine.await;
                Err(Error::Stopped)
            }
        }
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
    listen: Option<SocketAddr>,
    setup: Option<ErasedFlow>,
    command_timeout: Duration,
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
    /// the connection.
    #[must_use]
    pub fn heartbeat(mut self, interval: Duration, timeout: Duration) -> Self {
        self.config.ping_interval = interval;
        self.config.idle_timeout = timeout;
        self
    }

    /// Sets the size of the largest message a Remote may send, in bytes. A connection that
    /// sends a larger one is closed. The default is 256 KiB.
    #[must_use]
    pub fn max_message_size(mut self, bytes: usize) -> Self {
        self.config.max_message_size = bytes;
        self
    }

    /// Sets which messages are logged. The default is [`MessageTracing::Off`].
    ///
    /// Traced messages are logged at debug level on the target `ucr_integration::msg`. In them
    /// the values of `token`, `access_token`, `refresh_token`, `password`, `pin` and
    /// `client_secret` and everything the user entered during setup are replaced by `***`, and
    /// strings longer than 256 characters by their length.
    #[must_use]
    pub fn message_tracing(mut self, tracing: MessageTracing) -> Self {
        self.config.tracing = tracing;
        self
    }

    /// Sets the setup flow of the driver: what happens when a user sets the driver up in a
    /// Remote. See [`SetupFlow`].
    ///
    /// Without a flow a setup completes at once, which suits a driver that needs no
    /// configuration.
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
        self.setup = Some(setup::erase(flow));
        self
    }

    /// Sets how long a [`CommandHandler`] may take for one command. A command that takes
    /// longer is answered as timed out and its handler call is dropped. The default is 10
    /// seconds.
    #[must_use]
    pub fn command_timeout(mut self, timeout: Duration) -> Self {
        self.command_timeout = timeout;
        self
    }

    /// Starts to listen. Remotes are served once the returned [`Integration`] runs; handles
    /// work from now on, so entities can be added before the first Remote connects.
    ///
    /// # Errors
    ///
    /// [`Error::Bind`] if the address cannot be listened on.
    pub async fn bind(self) -> Result<Integration, Error> {
        let port = self.metadata.port().unwrap_or(DEFAULT_PORT);
        let addr = self
            .listen
            .unwrap_or_else(|| SocketAddr::from(([0, 0, 0, 0], port)));
        let bind = |source| Error::Bind { addr, source };
        let listener = TcpListener::bind(addr).await.map_err(bind)?;
        let local_addr = listener.local_addr().map_err(bind)?;

        let (commands, commands_rx) = mpsc::channel(COMMAND_QUEUE);
        let mut core = Core::new(Arc::new(self.metadata), self.config.token.clone());
        if self.setup.is_some() {
            core = core.with_setup_flow();
        }
        let stop = CancellationToken::new();
        let engine = tokio::spawn(engine::run(
            core,
            commands_rx,
            commands.downgrade(),
            self.setup,
            stop.clone(),
        ));
        Ok(Integration {
            listener,
            local_addr,
            config: Arc::new(self.config),
            command_timeout: self.command_timeout,
            commands,
            engine,
            _stop_on_drop: stop.clone().drop_guard(),
            stop,
        })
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
}

impl IntegrationHandle {
    /// Tells the Remotes whether the driver can reach its devices.
    ///
    /// The state is `Disconnected` until it is set. A change is sent to every connected Remote
    /// that is not in standby; setting the current state again sends nothing.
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
        let (wanted, wanted_rx) = watch::channel(false);
        let (reply, result) = oneshot::channel();
        let add = Command::AddDevice {
            id: id.clone(),
            wanted,
            reply,
        };
        self.commands.send(add).await.map_err(|_| Error::Stopped)?;
        result.await.map_err(|_| Error::Stopped)??;

        let lane = Lane::spawn(self.commands.clone(), self.command_timeout);
        Ok(DeviceHandle::new(
            &id,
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
