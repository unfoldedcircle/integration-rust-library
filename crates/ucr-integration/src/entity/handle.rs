//! What a driver holds of an entity it added.

use std::fmt;
use std::future::Future;
use std::marker::PhantomData;
use std::sync::Arc;

use tokio::sync::{mpsc, oneshot};

use super::worker::{Lane, Registered};
use super::{CommandError, Entity, EntityKind};
use crate::Error;
use crate::engine::core::{Input, Instance};
use crate::engine::{Command, Executor};
use crate::media::{self, ErasedBrowser, MediaBrowser};
use crate::voice::{self, VoiceHandler};

/// A handler that is shared with the media browser of its entity.
struct Shared<H>(Arc<H>);

impl<K: EntityKind, H: CommandHandler<K>> CommandHandler<K> for Shared<H> {
    fn command(
        &self,
        entity: &EntityHandle<K>,
        command: K::Command,
    ) -> impl Future<Output = Result<(), CommandError>> + Send {
        self.0.command(entity, command)
    }
}

/// Adds a media player entity whose handler is also its media browser.
pub(crate) async fn add_media_player<H>(
    commands: &mpsc::Sender<Command>,
    lane: &Lane,
    device: Option<(String, Instance)>,
    entity: Entity<super::MediaPlayer>,
    handler: H,
) -> Result<EntityHandle<super::MediaPlayer>, Error>
where
    H: CommandHandler<super::MediaPlayer> + MediaBrowser,
{
    let handler = Arc::new(handler);
    let browser = media::erase(handler.clone());
    add_with(
        commands,
        lane,
        device,
        entity,
        Shared(handler),
        Some(browser),
    )
    .await
}

/// Adds a voice assistant entity to the driver, with its voice handler.
pub(crate) async fn add_voice_assistant(
    commands: &mpsc::Sender<Command>,
    device: Option<(String, Instance)>,
    entity: Entity<super::VoiceAssistant>,
    handler: impl VoiceHandler,
) -> Result<EntityHandle<super::VoiceAssistant>, Error> {
    if entity.id().is_empty() {
        return Err(Error::InvalidEntity("the id is empty".into()));
    }
    <super::VoiceAssistant as EntityKind>::validate(&entity.def.features, &entity.def.options)
        .map_err(Error::InvalidEntity)?;
    let handle = EntityHandle::new(entity.id(), commands.clone());
    let (reply, result) = oneshot::channel();
    let add = Command::AddEntity {
        def: entity.def,
        attributes: entity.attributes,
        instance: handle.instance,
        device,
        executor: Executor::Voice(voice::erase(handler)),
        browser: None,
        reply,
    };
    commands.send(add).await.map_err(|_| Error::Stopped)?;
    result.await.map_err(|_| Error::Stopped)??;
    Ok(handle)
}

/// Adds an entity to the driver, with its handler in the given lane.
pub(crate) async fn add<K: EntityKind>(
    commands: &mpsc::Sender<Command>,
    lane: &Lane,
    device: Option<(String, Instance)>,
    entity: Entity<K>,
    handler: impl CommandHandler<K>,
) -> Result<EntityHandle<K>, Error> {
    add_with(commands, lane, device, entity, handler, None).await
}

async fn add_with<K: EntityKind>(
    commands: &mpsc::Sender<Command>,
    lane: &Lane,
    device: Option<(String, Instance)>,
    entity: Entity<K>,
    handler: impl CommandHandler<K>,
    browser: Option<ErasedBrowser>,
) -> Result<EntityHandle<K>, Error> {
    if entity.id().is_empty() {
        return Err(Error::InvalidEntity("the id is empty".into()));
    }
    K::validate(&entity.def.features, &entity.def.options).map_err(Error::InvalidEntity)?;
    let handle = EntityHandle::new(entity.id(), commands.clone());
    // The handler first, so that the first command for the entity finds it.
    let Registered { key, removed } = lane.register(handle.clone(), handler).await?;
    // Until the engine has the add, dropping it or failing to send it forgets the handler.
    // Afterwards the engine decides, and forgets the handler of an add it rejects.
    let unsent = removed.clone().drop_guard();

    let (reply, result) = oneshot::channel();
    let add = Command::AddEntity {
        def: entity.def,
        attributes: entity.attributes,
        instance: handle.instance,
        device,
        executor: Executor::Lane {
            jobs: lane.jobs(),
            key,
            removed,
        },
        browser,
        reply,
    };
    commands.send(add).await.map_err(|_| Error::Stopped)?;
    unsent.disarm();
    result.await.map_err(|_| Error::Stopped)??;
    Ok(handle)
}

/// Executes the commands a Remote sends for an entity.
///
/// The library calls [`command`](Self::command) for one command of the entity at a time, in the
/// order the commands arrived, on a task of its own: the connections to the Remotes, entities
/// without a device and the entities of other devices are not held up while it runs. The
/// entities of one [device](crate::DeviceHandle) share that task, so their commands wait for
/// each other. A command has the command timeout (10 seconds unless
/// [configured](crate::IntegrationBuilder::command_timeout)) from its arrival, the time it waits
/// behind other commands included: a call that is not done by then is dropped, a command whose
/// time ran out while it waited is not run, and the Remote is told that the command timed out.
///
/// Return as soon as the device took the command. For work that takes longer, such as a send
/// that repeats while a button is held, start a task of its own, return `Ok`, and let the next
/// command stop it between two steps; the example `long_command` shows how. A handler that waits
/// for such work holds up every command of its device.
///
/// When the device confirms the command, report the new state with
/// [`EntityHandle::update`]: the Remote shows what the entity reports, not what was commanded.
///
/// Do not block the thread in a handler, for example with a blocking network call; use
/// asynchronous I/O or [`tokio::task::spawn_blocking`].
///
/// ```
/// use ucr_integration::entity::{CommandError, CommandHandler, EntityHandle, Switch, SwitchCommand, SwitchState};
///
/// struct Relay { /* the connection to the device */ }
///
/// impl CommandHandler<Switch> for Relay {
///     async fn command(&self, entity: &EntityHandle<Switch>, command: SwitchCommand) -> Result<(), CommandError> {
///         let on = match command {
///             SwitchCommand::On => true,
///             SwitchCommand::Off => false,
///             _ => return Err(CommandError::NotImplemented("only on and off".into())),
///         };
///         // Send it to the device here, and fail with `CommandError::ServiceUnavailable` if
///         // the device cannot be reached.
///         let state = if on { SwitchState::On } else { SwitchState::Off };
///         entity.update(state).await.ok();
///         Ok(())
///     }
/// }
/// ```
///
/// A closure or function that takes the handle by value and the command is a handler too:
///
/// ```
/// use ucr_integration::entity::{Button, ButtonCommand, CommandError, EntityHandle};
///
/// async fn restart(_entity: EntityHandle<Button>, _command: ButtonCommand) -> Result<(), CommandError> {
///     Ok(())
/// }
/// # fn is_handler(_: impl ucr_integration::entity::CommandHandler<Button>) {}
/// # is_handler(restart);
/// ```
///
/// A panic in a handler is caught: the Remote gets an error response, and the next command of
/// the device runs. This needs unwinding: built with `panic = "abort"`, the driver ends instead.
pub trait CommandHandler<K: EntityKind>: Send + Sync + 'static {
    /// Executes a command for `entity`.
    ///
    /// Returning `Ok` tells the Remote that the command was accepted. An error is sent to the
    /// Remote with its status code and text.
    fn command(
        &self,
        entity: &EntityHandle<K>,
        command: K::Command,
    ) -> impl Future<Output = Result<(), CommandError>> + Send;
}

impl<K, F, Fut> CommandHandler<K> for F
where
    K: EntityKind,
    F: Fn(EntityHandle<K>, K::Command) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = Result<(), CommandError>> + Send,
{
    fn command(
        &self,
        entity: &EntityHandle<K>,
        command: K::Command,
    ) -> impl Future<Output = Result<(), CommandError>> + Send {
        self(entity.clone(), command)
    }
}

/// An entity of a running driver. Returned by
/// [`IntegrationHandle::add_entity`](crate::IntegrationHandle::add_entity).
///
/// Handles are cheap to clone and can be used from any task. Dropping a handle does not remove
/// the entity.
pub struct EntityHandle<K: EntityKind> {
    id: Arc<str>,
    /// Which entity of this id the handle belongs to.
    instance: Instance,
    commands: mpsc::Sender<Command>,
    kind: PhantomData<fn() -> K>,
}

/// How many updates of a [test handle](EntityHandle::for_test) wait to be read.
#[cfg(any(test, feature = "testing"))]
const TEST_UPDATES: usize = 256;

#[cfg(any(test, feature = "testing"))]
impl<K: EntityKind> EntityHandle<K> {
    /// A handle of an entity of no running driver, for the test of a command handler, and the
    /// updates the handler reports with it. Needs the feature `testing`; enable it in the
    /// dev-dependencies of the driver.
    ///
    /// [`update`](Self::update) keeps the attributes for [`ReportedUpdates`]; the other
    /// calls of the handle fail with [`Error::Stopped`]. At most 256 updates wait to be read.
    ///
    /// ```
    /// use ucr_integration::entity::{
    ///     CommandError, CommandHandler, EntityHandle, Switch, SwitchCommand, SwitchState,
    /// };
    ///
    /// async fn switch(lamp: EntityHandle<Switch>, command: SwitchCommand) -> Result<(), CommandError> {
    ///     match command {
    ///         SwitchCommand::On => lamp.update(SwitchState::On).await.ok(),
    ///         _ => return Err(CommandError::NotImplemented("only on".into())),
    ///     };
    ///     Ok(())
    /// }
    ///
    /// # #[tokio::main(flavor = "current_thread")]
    /// # async fn main() {
    /// let (lamp, mut updates) = EntityHandle::<Switch>::for_test("switch.lamp");
    /// switch(lamp.clone(), SwitchCommand::On).await.unwrap();
    /// assert_eq!(updates.next().unwrap()["state"], "ON");
    ///
    /// let error = switch(lamp, SwitchCommand::Toggle).await.unwrap_err();
    /// assert_eq!(error.status(), 501);
    /// assert!(updates.next().is_none());
    /// # }
    /// ```
    pub fn for_test(id: &str) -> (Self, ReportedUpdates) {
        let (commands, received) = mpsc::channel(TEST_UPDATES);
        (Self::new(id, commands), ReportedUpdates { received })
    }
}

/// The updates a [test handle](EntityHandle::for_test) reported. Needs the feature `testing`.
#[cfg(any(test, feature = "testing"))]
#[derive(Debug)]
pub struct ReportedUpdates {
    received: mpsc::Receiver<Command>,
}

/// The attributes of each update, by their names in the Integration API, such as
/// `{"state": "ON"}`. `next` returns `None` when no update waits; a later update is returned by
/// a later call.
#[cfg(any(test, feature = "testing"))]
impl Iterator for ReportedUpdates {
    type Item = serde_json::Map<String, serde_json::Value>;

    fn next(&mut self) -> Option<Self::Item> {
        while let Ok(command) = self.received.try_recv() {
            if let Command::Input(Input::UpdateEntity { attributes, .. }) = command {
                return Some(attributes);
            }
        }
        None
    }
}

impl<K: EntityKind> EntityHandle<K> {
    pub(crate) fn new(id: &str, commands: mpsc::Sender<Command>) -> Self {
        Self {
            id: id.into(),
            instance: Instance::next(),
            commands,
            kind: PhantomData,
        }
    }

    /// The id of the entity.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Reports attributes of the entity, usually because the device reported a change.
    ///
    /// Call it whenever the device says something, whether or not a Remote is connected: the
    /// library keeps the attributes and sends what changed to the Remotes that use the entity.
    /// Reporting a value the entity already has sends nothing.
    ///
    /// An update of an entity that was removed is ignored, also when an entity with the same
    /// id was added since: a handle belongs to the one entity it was returned for.
    ///
    /// # Errors
    ///
    /// [`Error::Stopped`] if the driver is not running anymore.
    pub async fn update(&self, update: impl Into<K::Update>) -> Result<(), Error> {
        let attributes = K::attributes(update.into());
        if attributes.is_empty() {
            return Ok(());
        }
        let id = self.id.to_string();
        let instance = self.instance;
        self.commands
            .send(Command::Input(Input::UpdateEntity {
                id,
                instance,
                attributes,
            }))
            .await
            .map_err(|_| Error::Stopped)
    }

    /// Replaces the definition of the entity, for example after the device got new features.
    ///
    /// The attributes of the entity and the subscriptions of the Remotes are kept; attributes
    /// set on `entity` are not applied. Remotes that support it are told about the new
    /// definition, others see it when they request the available entities again.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidEntity`] if `entity` has another id or a definition that cannot be
    /// used, [`Error::UnknownEntity`] if the entity was removed (also when an entity with the
    /// same id was added since), [`Error::Stopped`] if the
    /// driver is not running anymore.
    pub async fn redefine(&self, entity: Entity<K>) -> Result<(), Error> {
        if entity.id() != &*self.id {
            return Err(Error::InvalidEntity(format!(
                "the definition has the id `{}`, the entity has the id `{}`",
                entity.id(),
                self.id
            )));
        }
        K::validate(&entity.def.features, &entity.def.options).map_err(Error::InvalidEntity)?;
        let (reply, result) = oneshot::channel();
        let def = entity.def;
        let instance = self.instance;
        self.request(
            Command::RedefineEntity {
                def,
                instance,
                reply,
            },
            result,
        )
        .await
    }

    /// Removes the entity from the driver. Removing an entity that was removed already does
    /// nothing, also when an entity with the same id was added since.
    ///
    /// Remotes that support it are told. An entity the user configured stays configured in the
    /// Remote and is shown as unavailable. A command that is running finishes; commands that
    /// are waiting behind it are then answered as not found.
    ///
    /// # Errors
    ///
    /// [`Error::Stopped`] if the driver is not running anymore.
    pub async fn remove(&self) -> Result<(), Error> {
        let (reply, result) = oneshot::channel();
        let id = self.id.to_string();
        let instance = self.instance;
        self.request(
            Command::RemoveEntity {
                id,
                instance,
                reply,
            },
            result,
        )
        .await
    }

    /// Sends a command to the engine and waits for its answer.
    async fn request(
        &self,
        command: Command,
        result: oneshot::Receiver<Result<(), Error>>,
    ) -> Result<(), Error> {
        self.commands
            .send(command)
            .await
            .map_err(|_| Error::Stopped)?;
        result.await.map_err(|_| Error::Stopped)?
    }
}

impl<K: EntityKind> Clone for EntityHandle<K> {
    fn clone(&self) -> Self {
        Self {
            id: self.id.clone(),
            instance: self.instance,
            commands: self.commands.clone(),
            kind: PhantomData,
        }
    }
}

impl<K: EntityKind> fmt::Debug for EntityHandle<K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EntityHandle")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}
