//! Devices: what the entities of a driver belong to.

use std::fmt;
use std::sync::Arc;

use tokio::sync::{mpsc, oneshot, watch};

use crate::Error;
use crate::engine::Command;
use crate::engine::core::{Input, Instance};
use crate::entity::worker::Lane;
use crate::entity::{
    self, CommandHandler, Entity, EntityHandle, EntityKind, MediaPlayer, VoiceAssistant,
};
use crate::media::MediaBrowser;
use crate::voice::VoiceHandler;

/// Whether the driver is connected to a device.
///
/// The driver sets it with [`DeviceHandle::set_connection`]. The library derives from it what
/// Remotes see of the entities of the device, and nothing else: the
/// [`DeviceState`](crate::DeviceState) is the state of the driver, which a device does not
/// change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum DeviceConnection {
    /// The driver is connected to the device.
    Connected,
    /// The driver is connecting to the device. Its entities stay as they were: unavailable
    /// after the device was unreachable, else with their state.
    Connecting,
    /// The driver is not connected to the device, on purpose: nobody uses it at the moment.
    /// The entities keep the state they had. A new device is in this state.
    Disconnected,
    /// The driver cannot reach the device. Its entities are shown as unavailable.
    Unreachable,
}

impl DeviceConnection {
    /// Whether Remotes see the entities of the device as unavailable in this connection,
    /// given whether they did before. Connecting changes nothing: a device that connects at
    /// once would otherwise make its entities unavailable for a moment.
    pub(crate) fn hides_entities(self, hidden_before: bool) -> bool {
        match self {
            Self::Connecting => hidden_before,
            Self::Unreachable => true,
            Self::Connected | Self::Disconnected => false,
        }
    }
}

/// A device of a running driver. Returned by
/// [`IntegrationHandle::add_device`](crate::IntegrationHandle::add_device).
///
/// A device groups entities. The driver tells the library whether it is connected to the device,
/// and the library does the rest:
///
/// - While the device is [unreachable](DeviceConnection::Unreachable), and while it
///   [connects](DeviceConnection::Connecting) again after that, Remotes see its entities as
///   unavailable. The attributes of the entities are kept and shown again when the device is
///   back. A device that connects after it was connected or disconnected keeps the states of
///   its entities while it connects.
/// - [`wanted`](Self::wanted) tells whether a Remote uses the device at the moment.
/// - Commands for the entities of a device are executed one at a time, in the order they
///   arrived. A held button of a remote entity with
///   [press-and-hold](crate::entity::Remote#press-and-hold) owns the device until its release:
///   no other command runs between its `Hold` and its `Release`.
///
/// [`Connecting`](DeviceConnection::Connecting) is optional: a driver can go from
/// [`Disconnected`](DeviceConnection::Disconnected) to
/// [`Connected`](DeviceConnection::Connected) directly.
/// [`Supervisor`](crate::supervisor::Supervisor) always reports `Connecting`, and
/// `Unreachable` when an attempt fails. An entity can also report `Unavailable` as its own
/// state, for example a zone of a receiver that is switched off at the mains, while the device
/// is connected.
///
/// Handles are cheap to clone and can be used from any task. Dropping a handle does not remove
/// the device.
///
/// ```no_run
/// use ucr_integration::DeviceConnection;
/// use ucr_integration::entity::{CommandError, EntityHandle, Switch, SwitchCommand};
///
/// # async fn connect() -> Result<(), ()> { Ok(()) }
/// # async fn example(handle: ucr_integration::IntegrationHandle) -> Result<(), ucr_integration::Error> {
/// let bridge = handle.add_device("bridge-1").await?;
/// bridge
///     .add_entity(
///         Switch::entity("switch.kitchen", "Kitchen"),
///         |_: EntityHandle<Switch>, _: SwitchCommand| async { Ok::<(), CommandError>(()) },
///     )
///     .await?;
///
/// // Be connected while a Remote uses the device.
/// let mut wanted = bridge.wanted();
/// loop {
///     wanted.wait_for(true).await?;
///     bridge.set_connection(DeviceConnection::Connecting).await?;
///     let connection = match connect().await {
///         Ok(()) => DeviceConnection::Connected,
///         Err(()) => DeviceConnection::Unreachable,
///     };
///     bridge.set_connection(connection).await?;
///
///     wanted.wait_for(false).await?;
///     bridge.set_connection(DeviceConnection::Disconnected).await?;
/// }
/// # }
/// ```
#[derive(Clone)]
pub struct DeviceHandle {
    id: Arc<str>,
    /// Which device of this id the handle belongs to.
    instance: Instance,
    commands: mpsc::Sender<Command>,
    /// Executes the commands of the entities of the device, one at a time.
    lane: Lane,
    wanted: watch::Receiver<Use>,
}

impl DeviceHandle {
    pub(crate) fn new(
        id: &str,
        instance: Instance,
        commands: mpsc::Sender<Command>,
        lane: Lane,
        wanted: watch::Receiver<Use>,
    ) -> Self {
        Self {
            id: id.into(),
            instance,
            commands,
            lane,
            wanted,
        }
    }

    /// The id of the device.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Whether the device of this handle was removed. The engine closes the `wanted` channel
    /// of a device it removes; a device added later with the same id has a channel of its own.
    fn removed(&self) -> bool {
        self.wanted.has_changed().is_err()
    }

    /// The device for an entity to add, unless the device was removed.
    fn device(&self) -> Result<Option<(String, Instance)>, Error> {
        if self.commands.is_closed() {
            Err(Error::Stopped)
        } else if self.removed() {
            Err(Error::UnknownDevice(self.id.to_string()))
        } else {
            Ok(Some((self.id.to_string(), self.instance)))
        }
    }

    /// Adds an entity that belongs to the device. See
    /// [`IntegrationHandle::add_entity`](crate::IntegrationHandle::add_entity).
    ///
    /// # Errors
    ///
    /// [`Error::DuplicateEntity`] if an entity with the same id exists in the driver,
    /// [`Error::InvalidEntity`] if the id is empty, [`Error::UnknownDevice`] if the device of
    /// this handle was removed, also when a device with the same id was added since,
    /// [`Error::Stopped`] if the driver is not running anymore.
    pub async fn add_entity<K: EntityKind>(
        &self,
        entity: Entity<K>,
        handler: impl CommandHandler<K>,
    ) -> Result<EntityHandle<K>, Error> {
        let device = self.device()?;
        entity::add(&self.commands, &self.lane, device, entity, handler).await
    }

    /// Adds a media player entity that belongs to the device and whose media a Remote can
    /// browse and search. See
    /// [`IntegrationHandle::add_media_player`](crate::IntegrationHandle::add_media_player).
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
        let device = self.device()?;
        entity::add_media_player(&self.commands, &self.lane, device, entity, handler).await
    }

    /// Adds a voice assistant entity that belongs to the device. See
    /// [`IntegrationHandle::add_voice_assistant`](crate::IntegrationHandle::add_voice_assistant).
    ///
    /// # Errors
    ///
    /// As [`add_entity`](Self::add_entity).
    pub async fn add_voice_assistant(
        &self,
        entity: Entity<VoiceAssistant>,
        handler: impl VoiceHandler,
    ) -> Result<EntityHandle<VoiceAssistant>, Error> {
        let device = self.device()?;
        entity::add_voice_assistant(&self.commands, device, entity, handler).await
    }

    /// Tells the library whether the driver is connected to the device. Setting the connection
    /// the device already has does nothing, as does setting it for a device that was removed,
    /// also when a device with the same id was added since.
    ///
    /// # Errors
    ///
    /// [`Error::Stopped`] if the driver is not running anymore.
    pub async fn set_connection(&self, connection: DeviceConnection) -> Result<(), Error> {
        if self.removed() && !self.commands.is_closed() {
            return Ok(());
        }
        let device = self.id.to_string();
        let instance = self.instance;
        self.commands
            .send(Command::Input(Input::SetConnection {
                device,
                instance,
                connection,
            }))
            .await
            .map_err(|_| Error::Stopped)
    }

    /// Whether a Remote uses the device at the moment, as a value that can be waited on.
    ///
    /// A device is wanted while at least one Remote is connected, not in standby, has not asked
    /// the driver to disconnect, and is subscribed to at least one entity of the device. A
    /// driver that connects to its device only while it is wanted saves the battery of the
    /// device and of the Remote.
    ///
    /// [`Wanted::woken`] tells each time a Remote starts to use the device, which is the
    /// moment to connect to it again or to read its state again.
    pub fn wanted(&self) -> Wanted {
        let seen = *self.wanted.borrow();
        Wanted {
            device: self.wanted.clone(),
            seen,
        }
    }

    /// Removes the device and all its entities from the driver. Removing a device that was
    /// removed already does nothing, also when a device with the same id was added since.
    ///
    /// # Errors
    ///
    /// [`Error::Stopped`] if the driver is not running anymore.
    pub async fn remove(&self) -> Result<(), Error> {
        let (reply, result) = oneshot::channel();
        let id = self.id.to_string();
        let instance = self.instance;
        let remove = Command::RemoveDevice {
            id,
            instance,
            reply,
        };
        self.commands
            .send(remove)
            .await
            .map_err(|_| Error::Stopped)?;
        result.await.map_err(|_| Error::Stopped)?
    }
}

impl fmt::Debug for DeviceHandle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DeviceHandle")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

/// How a device is used, as the engine tells the driver.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Use {
    /// Whether a Remote uses the device at the moment.
    pub(crate) wanted: bool,
    /// How often a Remote started to use the device.
    pub(crate) wakes: u64,
}

/// Whether a Remote uses a device at the moment. Returned by [`DeviceHandle::wanted`].
///
/// A clone remembers on its own what it has seen. To wait for a change and a wake in one
/// `select!`, wait on two clones: [`changed`](Self::changed) on one, [`woken`](Self::woken)
/// on the other. The value and the wakes change in one step, so a clone that sees the device
/// wanted also sees the wake that came with it.
#[derive(Debug, Clone)]
pub struct Wanted {
    device: watch::Receiver<Use>,
    /// What the owner of this value saw last.
    seen: Use,
}

impl Wanted {
    /// The channel and what was seen of it.
    pub(crate) fn into_parts(self) -> (watch::Receiver<Use>, Use) {
        (self.device, self.seen)
    }

    /// Takes everything that happened so far as seen. Returns whether a Remote started to use
    /// the device since the last look.
    pub(crate) fn catch_up(&mut self) -> bool {
        let seen = self.seen.wakes;
        self.seen = *self.device.borrow();
        self.seen.wakes != seen
    }

    /// Whether the device is wanted now.
    pub fn get(&self) -> bool {
        self.device.borrow().wanted
    }

    /// Waits until the value changes and returns the new value. The first call waits for a
    /// change since [`DeviceHandle::wanted`] was called.
    ///
    /// A value that changes and changes back before anyone looked is no change. To learn
    /// that a Remote came back, wait for [`woken`](Self::woken).
    ///
    /// # Errors
    ///
    /// [`Error::Stopped`] if the device was removed or the driver is not running anymore.
    pub async fn changed(&mut self) -> Result<bool, Error> {
        let seen = self.seen.wanted;
        let changed = self.device.wait_for(|device| device.wanted != seen).await;
        self.seen.wanted = changed.map_err(|_| Error::Stopped)?.wanted;
        Ok(self.seen.wanted)
    }

    /// Waits until the device is wanted, or not wanted. Returns at once if it is so already.
    ///
    /// # Errors
    ///
    /// [`Error::Stopped`] if the device was removed or the driver is not running anymore.
    pub async fn wait_for(&mut self, wanted: bool) -> Result<(), Error> {
        let reached = self.device.wait_for(|device| device.wanted == wanted).await;
        self.seen.wanted = reached.map_err(|_| Error::Stopped)?.wanted;
        Ok(())
    }

    /// Waits until a Remote starts to use the device: it woke up from standby, asked to
    /// connect again (also when it used the device already), or subscribed to the first entity
    /// of the device. The `connect` that follows the subscription at the start of a session is
    /// no second wake. Returns at once if that happened since the last call, or since
    /// [`DeviceHandle::wanted`] was called.
    ///
    /// Other than a change of the value, this is not lost when the device is already wanted
    /// by another Remote, or when a Remote leaves and comes back before the driver looked.
    ///
    /// # Errors
    ///
    /// [`Error::Stopped`] if the device was removed or the driver is not running anymore.
    pub async fn woken(&mut self) -> Result<(), Error> {
        let seen = self.seen.wakes;
        let woken = self.device.wait_for(|device| device.wakes != seen).await;
        self.seen.wakes = woken.map_err(|_| Error::Stopped)?.wakes;
        Ok(())
    }
}
