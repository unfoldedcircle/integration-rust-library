//! The devices a driver is configured with.

use std::path::Path;
use std::sync::Arc;

use serde::Serialize;
use serde::de::DeserializeOwned;
use tokio::sync::{Mutex, oneshot, watch};
use tracing::{error, warn};

use super::{ConfigError, ConfigStore};

/// A device as a driver stores it: what the driver needs to connect to it again, such as
/// its address and credentials.
///
/// ```
/// use serde::{Deserialize, Serialize};
/// use ucr_integration::config::DeviceConfig;
///
/// #[derive(Clone, PartialEq, Serialize, Deserialize)]
/// struct Tv {
///     id: String,
///     name: String,
///     address: String,
/// }
///
/// impl DeviceConfig for Tv {
///     fn id(&self) -> &str {
///         &self.id
///     }
///     fn name(&self) -> &str {
///         &self.name
///     }
/// }
/// ```
///
/// To read a file of an older version of the driver, give new fields a `#[serde(default)]`.
pub trait DeviceConfig:
    Serialize + DeserializeOwned + Clone + PartialEq + Send + Sync + 'static
{
    /// What identifies the device among the devices of the driver, and stays the same when
    /// its address changes: a serial number, for example.
    fn id(&self) -> &str;

    /// The name of the device for the user.
    fn name(&self) -> &str;

    /// Whether the device has the id, which a search or a pairing found. The default is
    /// `self.id() == id`. A device with several ids, such as one per protocol, or whose id
    /// can change with an update of its firmware, returns `true` for each id it knows: the
    /// standard setup flow then does not add it a second time.
    fn matches(&self, id: &str) -> bool {
        self.id() == id
    }
}

/// Adds the device unless one with its id is in the list: an id is in the list once.
fn push_unique<D: DeviceConfig>(devices: &mut Vec<D>, device: D) {
    if devices.iter().any(|known| known.id() == device.id()) {
        warn!(
            id = device.id(),
            "a second device with the same id is left out"
        );
    } else {
        devices.push(device);
    }
}

/// How the devices of a [`DeviceStore`] changed.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum DeviceChange<D> {
    /// The device is new, or was stored when the driver started.
    Added(D),
    /// The device has other values than before. Compare them to see what changed, such as
    /// only its name, or a value the driver stored itself.
    Updated {
        /// The device as it was.
        old: D,
        /// The device as it is now.
        new: D,
    },
    /// The device is not configured anymore.
    Removed(D),
}

/// The devices a driver is configured with: a list that is kept in a file and can be
/// followed.
///
/// The setup of a driver changes the list (see
/// [`DeviceSetupFlow`](crate::setup::DeviceSetupFlow)), and the running driver follows it
/// with [`changes`](Self::changes) to add and remove its devices and entities:
///
/// ```no_run
/// use ucr_integration::config::{DeviceChange, DeviceConfig, DeviceStore};
///
/// # async fn example<Tv: DeviceConfig>(
/// #     handle: ucr_integration::IntegrationHandle,
/// # ) -> Result<(), Box<dyn std::error::Error>> {
/// let devices = DeviceStore::<Tv>::open("devices.json").await?;
/// let mut changes = devices.changes();
/// // First the stored devices, then what a setup changes.
/// while let Some(change) = changes.next().await {
///     match change {
///         DeviceChange::Added(tv) => {
///             let device = handle.add_device(tv.id()).await?;
///             // Add its entities and connect to it.
///         }
///         DeviceChange::Updated { old, new } => {
///             // Compare: a setup, a restored backup and the driver's own `update` all
///             // come here. The device and its entities stay; adding them again fails.
///             // - Entities: add new ones, `redefine` changed ones, such as a new name,
///             //   and `remove` the ones that are gone.
///             // - Connect again only if what the connection uses changed, such as the
///             //   address or the credentials.
///         }
///         DeviceChange::Removed(tv) => { /* Remove the device. */ }
///         _ => {}
///     }
/// }
/// # Ok(())
/// # }
/// ```
///
/// A change is in the file before the list shows it. Once its write has started, a change
/// completes even if its future is dropped, for example when a setup flow is ended after an
/// abort: the file and the list always agree.
///
/// A store is cheap to clone; the clones are the same list.
pub struct DeviceStore<D> {
    shared: Arc<Shared<D>>,
}

struct Shared<D> {
    file: ConfigStore<Vec<D>>,
    devices: watch::Sender<Arc<Vec<D>>>,
    /// Held while the list is changed, so that the file and the list agree.
    writing: Arc<Mutex<()>>,
    /// How often the file was written, for the tests.
    #[cfg(test)]
    writes: std::sync::atomic::AtomicUsize,
}

impl<D> Clone for DeviceStore<D> {
    fn clone(&self) -> Self {
        Self {
            shared: self.shared.clone(),
        }
    }
}

impl<D: DeviceConfig> std::fmt::Debug for DeviceStore<D> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DeviceStore")
            .field("path", &self.shared.file.path())
            .field("devices", &self.shared.devices.borrow().len())
            .finish()
    }
}

impl<D: DeviceConfig> DeviceStore<D> {
    /// Opens the list in the file with the given name in the
    /// [configuration directory](super::config_dir). A file that does not exist is an empty
    /// list.
    ///
    /// # Errors
    ///
    /// [`ConfigError::Io`] if the file exists and cannot be read, [`ConfigError::Format`] if
    /// its content is not a list of devices.
    pub async fn open(file_name: impl AsRef<Path>) -> Result<Self, ConfigError> {
        Self::with(ConfigStore::new(file_name)).await
    }

    /// Opens the list in the file of the given store.
    ///
    /// # Errors
    ///
    /// As [`open`](Self::open).
    pub async fn with(file: ConfigStore<Vec<D>>) -> Result<Self, ConfigError> {
        let mut devices: Vec<D> = Vec::new();
        for device in file.load().await?.unwrap_or_default() {
            push_unique(&mut devices, device);
        }
        let shared = Shared {
            file,
            devices: watch::Sender::new(Arc::new(devices)),
            writing: Arc::new(Mutex::new(())),
            #[cfg(test)]
            writes: std::sync::atomic::AtomicUsize::new(0),
        };
        Ok(Self {
            shared: Arc::new(shared),
        })
    }

    /// The devices, in the order they were added.
    pub fn all(&self) -> Vec<D> {
        self.shared.devices.borrow().to_vec()
    }

    /// The device with the id.
    pub fn get(&self, id: &str) -> Option<D> {
        let devices = self.shared.devices.borrow();
        devices.iter().find(|device| device.id() == id).cloned()
    }

    /// The configured device that [matches](DeviceConfig::matches) the id, which a search or a
    /// pairing found.
    pub fn matching(&self, id: &str) -> Option<D> {
        let devices = self.shared.devices.borrow();
        devices.iter().find(|device| device.matches(id)).cloned()
    }

    /// Whether a device with the id is configured.
    pub fn contains(&self, id: &str) -> bool {
        let devices = self.shared.devices.borrow();
        devices.iter().any(|device| device.id() == id)
    }

    /// Whether no device is configured.
    pub fn is_empty(&self) -> bool {
        self.shared.devices.borrow().is_empty()
    }

    /// Adds the device, or replaces the device with the same id.
    ///
    /// # Errors
    ///
    /// [`ConfigError`] if the file cannot be written. The list is then as it was.
    pub async fn add_or_update(&self, device: D) -> Result<(), ConfigError> {
        self.change(
            |devices| match devices.iter_mut().find(|known| known.id() == device.id()) {
                Some(known) => *known = device,
                None => devices.push(device),
            },
        )
        .await
    }

    /// Changes the device with the id in place, such as an address the driver learned, and
    /// returns whether there is one. The change is made on the device as it is stored at that
    /// moment: a change of the setup that is stored meanwhile, such as new credentials, is
    /// not overwritten with an older copy, as it would be with [`get`](Self::get) and
    /// [`add_or_update`](Self::add_or_update).
    ///
    /// A change of the id replaces another device with that id.
    ///
    /// # Errors
    ///
    /// [`ConfigError`] if the file cannot be written. The list is then as it was.
    pub async fn update(&self, id: &str, change: impl FnOnce(&mut D)) -> Result<bool, ConfigError> {
        let mut found = false;
        self.change(|devices| {
            let Some(index) = devices.iter().position(|known| known.id() == id) else {
                return;
            };
            found = true;
            change(&mut devices[index]);
            // The device keeps its place; another one with its new id goes.
            let new_id = devices[index].id().to_owned();
            let mut position = 0;
            devices.retain(|device| {
                let keep = position == index || device.id() != new_id;
                position += 1;
                keep
            });
        })
        .await?;
        Ok(found)
    }

    /// Removes the device with the id. Returns whether there was one.
    ///
    /// # Errors
    ///
    /// [`ConfigError`] if the file cannot be written. The list is then as it was.
    pub async fn remove(&self, id: &str) -> Result<bool, ConfigError> {
        let mut removed = false;
        self.change(|devices| {
            let before = devices.len();
            devices.retain(|device| device.id() != id);
            removed = devices.len() != before;
        })
        .await?;
        Ok(removed)
    }

    /// Removes all devices.
    ///
    /// # Errors
    ///
    /// [`ConfigError`] if the file cannot be written. The list is then as it was.
    pub async fn clear(&self) -> Result<(), ConfigError> {
        self.change(Vec::clear).await
    }

    /// Replaces all devices with `devices`, in their order, for example with a backup. Of
    /// devices with the same id the first is kept.
    ///
    /// # Errors
    ///
    /// [`ConfigError`] if the file cannot be written. The list is then as it was.
    pub async fn replace(&self, devices: Vec<D>) -> Result<(), ConfigError> {
        self.change(|list| {
            list.clear();
            for device in devices {
                push_unique(list, device);
            }
        })
        .await
    }

    /// Puts `device` in the place of the device with the id `id`, or adds it if there is
    /// none; with `only`, it becomes the one device. Another device with the id of `device`
    /// is removed. A device stored with the id `id` is merged with `device` first, as it is
    /// stored at that moment.
    pub(crate) async fn put(
        &self,
        id: &str,
        device: D,
        only: bool,
        merge: impl FnOnce(&D, D) -> D + Send,
    ) -> Result<(), ConfigError> {
        self.change(|devices| {
            let device = match devices.iter().find(|known| known.id() == id) {
                Some(stored) => merge(stored, device),
                None => device,
            };
            if only {
                *devices = vec![device];
                return;
            }
            devices.retain(|known| known.id() == id || known.id() != device.id());
            match devices.iter_mut().find(|known| known.id() == id) {
                Some(known) => *known = device,
                None => devices.push(device),
            }
        })
        .await
    }

    /// Adds the devices, or replaces the devices with their ids, in one write. A device in
    /// place of a stored one is merged with it first, as it is stored at that moment.
    pub(crate) async fn add_all(
        &self,
        devices: Vec<D>,
        mut merge: impl FnMut(&D, D) -> D + Send,
    ) -> Result<(), ConfigError> {
        self.change(|list| {
            for device in devices {
                match list.iter_mut().find(|known| known.id() == device.id()) {
                    Some(known) => *known = merge(known, device),
                    None => list.push(device),
                }
            }
        })
        .await
    }

    /// Replaces all devices with `devices`, as [`replace`](Self::replace) does, in one write.
    /// A device with the id of a stored one is merged with it first, as it is stored at that
    /// moment.
    pub(crate) async fn replace_merged(
        &self,
        devices: Vec<D>,
        mut merge: impl FnMut(&D, D) -> D + Send,
    ) -> Result<(), ConfigError> {
        self.change(|list| {
            let stored = std::mem::take(list);
            for device in devices {
                let device = match stored.iter().find(|known| known.id() == device.id()) {
                    Some(known) => merge(known, device),
                    None => device,
                };
                push_unique(list, device);
            }
        })
        .await
    }

    /// How often the file was written.
    #[cfg(test)]
    pub(crate) fn writes(&self) -> usize {
        self.shared
            .writes
            .load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Changes the list: first in the file, then for everyone.
    ///
    /// A change whose write has started always ends, with the file and the list in agreement,
    /// even if the caller stops waiting for it. A write that fails then is logged, since
    /// nobody else learns of it.
    async fn change(&self, change: impl FnOnce(&mut Vec<D>)) -> Result<(), ConfigError> {
        let writing = self.shared.writing.clone().lock_owned().await;
        let mut devices = self.all();
        change(&mut devices);
        if devices == **self.shared.devices.borrow() {
            return Ok(());
        }
        let shared = self.shared.clone();
        let (done, result) = oneshot::channel();
        let write = tokio::spawn(async move {
            let _writing = writing;
            let stored = shared.file.store(&devices).await;
            if stored.is_ok() {
                #[cfg(test)]
                shared
                    .writes
                    .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                shared.devices.send_replace(Arc::new(devices));
            }
            // The caller is gone, for example with an aborted setup.
            if let Err(Err(failed)) = done.send(stored) {
                let path = shared.file.path().display();
                error!(%path, error = %failed, "the devices could not be stored");
            }
        });
        if let Ok(result) = result.await {
            return result;
        }
        // The task ended without a result.
        match write.await {
            Ok(()) => unreachable!("the write task sends its result before it ends"),
            Err(error) if error.is_panic() => std::panic::resume_unwind(error.into_panic()),
            // The runtime is shutting down.
            Err(error) => Err(ConfigError::Io {
                path: self.shared.file.path().to_owned(),
                source: std::io::Error::other(error),
            }),
        }
    }

    /// Follows the list. The first changes are a [`DeviceChange::Added`] for each device
    /// that is configured now, so a driver handles the devices it starts with and the ones
    /// a setup adds later in one place.
    pub fn changes(&self) -> DeviceChanges<D> {
        DeviceChanges {
            devices: self.shared.devices.subscribe(),
            known: Vec::new(),
        }
    }
}

/// The changes of a [`DeviceStore`], one at a time. Returned by [`DeviceStore::changes`].
///
/// The changes are the differences between the list as its owner knows it from the changes
/// so far and the list as it is now. Whoever reads late gets fewer changes, never wrong
/// ones: a device that was added and removed meanwhile does not appear.
#[derive(Debug)]
pub struct DeviceChanges<D> {
    devices: watch::Receiver<Arc<Vec<D>>>,
    /// The list as the changes returned so far describe it.
    known: Vec<D>,
}

impl<D: DeviceConfig> DeviceChanges<D> {
    /// The next change: removed devices first, then changed and added ones in the order of
    /// the list. Waits while the list is as known. Returns `None` when the store is gone.
    pub async fn next(&mut self) -> Option<DeviceChange<D>> {
        loop {
            let current = self.devices.borrow_and_update().clone();
            if let Some(change) = self.difference(&current) {
                return Some(change);
            }
            self.devices.changed().await.ok()?;
        }
    }

    /// One difference between the known list and the current one, which is then known.
    fn difference(&mut self, current: &[D]) -> Option<DeviceChange<D>> {
        let position = |devices: &[D], id: &str| devices.iter().position(|d| d.id() == id);
        let gone = |known: &D| position(current, known.id()).is_none();
        if let Some(index) = self.known.iter().position(gone) {
            return Some(DeviceChange::Removed(self.known.remove(index)));
        }
        for device in current {
            match position(&self.known, device.id()) {
                Some(index) if self.known[index] != *device => {
                    let old = std::mem::replace(&mut self.known[index], device.clone());
                    return Some(DeviceChange::Updated {
                        old,
                        new: device.clone(),
                    });
                }
                Some(_) => {}
                None => {
                    self.known.push(device.clone());
                    return Some(DeviceChange::Added(device.clone()));
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use futures_util::FutureExt;
    use serde::Deserialize;

    use super::super::tests::TestDir;
    use super::*;

    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    struct Tv {
        id: String,
        name: String,
        #[serde(default)]
        address: String,
    }

    impl DeviceConfig for Tv {
        fn id(&self) -> &str {
            &self.id
        }
        fn name(&self) -> &str {
            &self.name
        }
    }

    fn tv(id: &str, address: &str) -> Tv {
        Tv {
            id: id.into(),
            name: format!("TV {id}"),
            address: address.into(),
        }
    }

    async fn open(dir: &TestDir) -> DeviceStore<Tv> {
        DeviceStore::with(ConfigStore::at(dir.0.join("devices.json")))
            .await
            .unwrap()
    }

    /// The next change, which is there already.
    async fn next(changes: &mut DeviceChanges<Tv>) -> DeviceChange<Tv> {
        let change = tokio::time::timeout(Duration::from_secs(2), changes.next()).await;
        change.expect("a change").expect("the store is there")
    }

    async fn no_change(changes: &mut DeviceChanges<Tv>) {
        let change = tokio::time::timeout(Duration::from_millis(50), changes.next()).await;
        assert!(change.is_err(), "unexpected change: {change:?}");
    }

    #[tokio::test]
    async fn devices_are_kept_in_the_file() {
        let dir = TestDir::new();
        let devices = open(&dir).await;
        assert!(devices.is_empty());
        assert!(devices.all().is_empty());

        devices.add_or_update(tv("a", "10.0.0.1")).await.unwrap();
        devices.add_or_update(tv("b", "10.0.0.2")).await.unwrap();
        // The same id replaces, in place.
        devices.add_or_update(tv("a", "10.0.0.9")).await.unwrap();
        assert_eq!(devices.all(), [tv("a", "10.0.0.9"), tv("b", "10.0.0.2")]);
        assert_eq!(devices.get("b"), Some(tv("b", "10.0.0.2")));
        assert_eq!(devices.get("c"), None);
        assert!(devices.contains("a") && !devices.contains("c"));

        // A driver that starts again.
        let again = open(&dir).await;
        assert_eq!(again.all(), devices.all());
        assert!(again.remove("a").await.unwrap());
        assert!(!again.remove("a").await.unwrap());
        again.clear().await.unwrap();
        assert!(open(&dir).await.is_empty());
    }

    #[tokio::test]
    async fn a_file_that_cannot_be_written_changes_nothing() {
        let dir = TestDir::new();
        let devices = open(&dir).await;
        devices.add_or_update(tv("a", "10.0.0.1")).await.unwrap();
        let mut changes = devices.changes();
        assert_eq!(
            next(&mut changes).await,
            DeviceChange::Added(tv("a", "10.0.0.1"))
        );

        // A directory where the file was.
        let file = dir.0.join("devices.json");
        std::fs::remove_file(&file).unwrap();
        std::fs::create_dir(&file).unwrap();
        let error = devices
            .add_or_update(tv("b", "10.0.0.2"))
            .await
            .unwrap_err();
        assert!(matches!(error, ConfigError::Io { .. }), "{error}");
        assert!(devices.remove("a").await.is_err());
        assert_eq!(devices.all(), [tv("a", "10.0.0.1")]);
        no_change(&mut changes).await;
    }

    #[tokio::test]
    async fn a_file_with_other_content_is_an_error_and_an_id_is_read_once() {
        let dir = TestDir::new();
        let file = dir.0.join("devices.json");
        std::fs::write(&file, r#"{ "devices": [] }"#).unwrap();
        let error = DeviceStore::<Tv>::with(ConfigStore::at(&file))
            .await
            .unwrap_err();
        assert!(matches!(error, ConfigError::Format { .. }), "{error}");

        // A file of an older version, with an id twice.
        let old = r#"[{ "id": "a", "name": "TV a" }, { "id": "a", "name": "Other" }]"#;
        std::fs::write(&file, old).unwrap();
        assert_eq!(open(&dir).await.all(), [tv("a", "")]);
    }

    #[tokio::test]
    async fn the_changes_start_with_the_stored_devices() {
        let dir = TestDir::new();
        let devices = open(&dir).await;
        devices.add_or_update(tv("a", "10.0.0.1")).await.unwrap();
        devices.add_or_update(tv("b", "10.0.0.2")).await.unwrap();

        let mut changes = devices.changes();
        assert_eq!(
            next(&mut changes).await,
            DeviceChange::Added(tv("a", "10.0.0.1"))
        );
        assert_eq!(
            next(&mut changes).await,
            DeviceChange::Added(tv("b", "10.0.0.2"))
        );
        no_change(&mut changes).await;

        // What a setup does, through another clone of the store.
        let setup = devices.clone();
        setup.add_or_update(tv("b", "10.0.0.7")).await.unwrap();
        assert_eq!(
            next(&mut changes).await,
            DeviceChange::Updated {
                old: tv("b", "10.0.0.2"),
                new: tv("b", "10.0.0.7")
            }
        );
        setup.remove("a").await.unwrap();
        assert_eq!(
            next(&mut changes).await,
            DeviceChange::Removed(tv("a", "10.0.0.1"))
        );
        // The same values again are no change.
        setup.add_or_update(tv("b", "10.0.0.7")).await.unwrap();
        no_change(&mut changes).await;
    }

    #[tokio::test]
    async fn a_device_is_changed_in_place() {
        let dir = TestDir::new();
        let devices = open(&dir).await;
        devices.add_or_update(tv("a", "10.0.0.1")).await.unwrap();
        devices.add_or_update(tv("b", "10.0.0.2")).await.unwrap();
        devices.add_or_update(tv("c", "10.0.0.3")).await.unwrap();

        let learned = |tv: &mut Tv| tv.address = "10.0.0.9".into();
        assert!(devices.update("b", learned).await.unwrap());
        assert!(!devices.update("x", learned).await.unwrap());
        let expected = [
            tv("a", "10.0.0.1"),
            tv("b", "10.0.0.9"),
            tv("c", "10.0.0.3"),
        ];
        assert_eq!(devices.all(), expected);
        assert_eq!(open(&dir).await.all(), expected);

        // A new id keeps the place and replaces the device that had it.
        let renamed = |tv: &mut Tv| tv.id = "c".into();
        assert!(devices.update("a", renamed).await.unwrap());
        let mut moved = tv("a", "10.0.0.1");
        moved.id = "c".into();
        assert_eq!(devices.all(), [moved, tv("b", "10.0.0.9")]);
    }

    #[tokio::test]
    async fn a_change_is_made_on_the_stored_device() {
        let dir = TestDir::new();
        let devices = open(&dir).await;
        devices.add_or_update(tv("a", "10.0.0.1")).await.unwrap();

        // A setup stores a new name while the driver's change waits for the lock.
        let writing = devices.shared.writing.clone().lock_owned().await;
        let driver = devices.clone();
        let change = tokio::spawn(async move {
            driver
                .update("a", |tv| tv.address = "10.0.0.9".into())
                .await
        });
        tokio::task::yield_now().await;
        let mut renamed = tv("a", "10.0.0.1");
        renamed.name = "Living room".into();
        devices
            .shared
            .devices
            .send_replace(Arc::new(vec![renamed.clone()]));
        drop(writing);
        assert!(change.await.unwrap().unwrap());

        // Both changes are kept.
        renamed.address = "10.0.0.9".into();
        assert_eq!(devices.all(), [renamed]);
    }

    #[tokio::test]
    async fn the_list_is_replaced_as_a_whole() {
        let dir = TestDir::new();
        let devices = open(&dir).await;
        devices.add_or_update(tv("a", "10.0.0.1")).await.unwrap();
        devices.add_or_update(tv("b", "10.0.0.2")).await.unwrap();
        let mut changes = devices.changes();
        next(&mut changes).await;
        next(&mut changes).await;

        // The same list again is no change.
        devices.replace(devices.all()).await.unwrap();
        no_change(&mut changes).await;

        let backup = vec![tv("c", "10.0.0.3"), tv("b", "10.0.0.9"), tv("c", "other")];
        devices.replace(backup).await.unwrap();
        assert_eq!(devices.all(), [tv("c", "10.0.0.3"), tv("b", "10.0.0.9")]);
        assert_eq!(open(&dir).await.all(), devices.all());
        assert_eq!(
            next(&mut changes).await,
            DeviceChange::Removed(tv("a", "10.0.0.1"))
        );
        let rest = [next(&mut changes).await, next(&mut changes).await];
        assert!(rest.contains(&DeviceChange::Updated {
            old: tv("b", "10.0.0.2"),
            new: tv("b", "10.0.0.9")
        }));
        assert!(rest.contains(&DeviceChange::Added(tv("c", "10.0.0.3"))));
        no_change(&mut changes).await;
    }

    #[tokio::test]
    async fn one_device_is_replaced_in_its_place() {
        let dir = TestDir::new();
        let devices = open(&dir).await;
        for id in ["a", "b", "c"] {
            devices.add_or_update(tv(id, "10.0.0.1")).await.unwrap();
        }

        devices
            .put("b", tv("d", "10.0.0.4"), false, keep)
            .await
            .unwrap();
        let expected = [
            tv("a", "10.0.0.1"),
            tv("d", "10.0.0.4"),
            tv("c", "10.0.0.1"),
        ];
        assert_eq!(devices.all(), expected);
        assert_eq!(open(&dir).await.all(), expected);

        // A device with the new id goes; an id that is not there adds the device.
        devices
            .put("d", tv("a", "10.0.0.9"), false, keep)
            .await
            .unwrap();
        assert_eq!(devices.all(), [tv("a", "10.0.0.9"), tv("c", "10.0.0.1")]);
        devices
            .put("x", tv("e", "10.0.0.5"), false, keep)
            .await
            .unwrap();
        assert_eq!(devices.all().len(), 3);
        // The one device.
        devices
            .put("y", tv("f", "10.0.0.6"), true, keep)
            .await
            .unwrap();
        assert_eq!(devices.all(), [tv("f", "10.0.0.6")]);
    }

    /// The device to put, unchanged.
    fn keep(_: &Tv, device: Tv) -> Tv {
        device
    }

    #[tokio::test]
    async fn a_device_is_merged_with_it_as_it_is_stored() {
        let dir = TestDir::new();
        let devices = open(&dir).await;
        devices.add_or_update(tv("a", "10.0.0.1")).await.unwrap();
        // The driver learned a new address meanwhile.
        devices
            .update("a", |device| device.address = "10.0.0.2".into())
            .await
            .unwrap();

        let merge = |stored: &Tv, edited: Tv| {
            assert_eq!(stored, &tv("a", "10.0.0.2"));
            Tv {
                address: stored.address.clone(),
                ..edited
            }
        };
        devices
            .put("a", tv("a", "10.0.0.1"), false, merge)
            .await
            .unwrap();
        assert_eq!(devices.all(), [tv("a", "10.0.0.2")]);
        // Nothing to merge with.
        let merge = |_: &Tv, _: Tv| -> Tv { panic!("no device to merge with") };
        devices
            .put("b", tv("b", "10.0.0.3"), false, merge)
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn devices_are_added_in_one_write() {
        let dir = TestDir::new();
        let devices = open(&dir).await;
        devices.add_or_update(tv("a", "10.0.0.1")).await.unwrap();
        let writes = devices.writes();

        // A new device is added at the end, one with a known id takes its place, merged.
        let added = vec![tv("b", "10.0.0.2"), tv("a", "10.0.0.9")];
        let merge = |stored: &Tv, edited: Tv| {
            assert_eq!(stored, &tv("a", "10.0.0.1"));
            edited
        };
        devices.add_all(added, merge).await.unwrap();
        assert_eq!(devices.writes(), writes + 1);
        let expected = [tv("a", "10.0.0.9"), tv("b", "10.0.0.2")];
        assert_eq!(devices.all(), expected);
        assert_eq!(open(&dir).await.all(), expected);
    }

    #[tokio::test]
    async fn a_device_in_place_of_a_stored_one_is_merged_in_a_replace() {
        let dir = TestDir::new();
        let devices = open(&dir).await;
        devices.add_or_update(tv("a", "10.0.0.1")).await.unwrap();
        devices.add_or_update(tv("b", "10.0.0.2")).await.unwrap();

        // `a` is merged with the stored one, `c` is new, `b` goes.
        let merge = |stored: &Tv, edited: Tv| {
            assert_eq!(stored, &tv("a", "10.0.0.1"));
            Tv {
                address: stored.address.clone(),
                ..edited
            }
        };
        let paired = vec![tv("c", "10.0.0.3"), tv("a", "10.0.0.9")];
        devices.replace_merged(paired, merge).await.unwrap();
        let expected = [tv("c", "10.0.0.3"), tv("a", "10.0.0.1")];
        assert_eq!(devices.all(), expected);
        assert_eq!(open(&dir).await.all(), expected);
    }

    #[tokio::test]
    async fn a_started_write_ends_when_the_caller_stops_waiting() {
        let dir = TestDir::new();
        let devices = open(&dir).await;
        let mut changes = devices.changes();

        // Dropped after the write has started: the lock is free, so the first poll starts it.
        let add = devices.add_or_update(tv("a", "10.0.0.1"));
        assert!(add.now_or_never().is_none());

        assert_eq!(
            next(&mut changes).await,
            DeviceChange::Added(tv("a", "10.0.0.1"))
        );
        assert_eq!(open(&dir).await.all(), devices.all());
    }

    #[tokio::test]
    async fn a_failed_write_is_logged_when_the_caller_stopped_waiting() {
        #[derive(Clone, Default)]
        struct Log(Arc<std::sync::Mutex<Vec<u8>>>);
        impl std::io::Write for Log {
            fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                self.0.lock().unwrap().extend_from_slice(bytes);
                Ok(bytes.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let log = Log::default();
        let writer = log.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_writer(move || writer.clone())
            .with_ansi(false)
            .finish();
        // The runtime of the test runs the write task on this thread.
        let _default = tracing::subscriber::set_default(subscriber);

        let dir = TestDir::new();
        let devices = open(&dir).await;
        devices.add_or_update(tv("a", "10.0.0.1")).await.unwrap();
        // A directory where the file was: every write fails.
        let file = dir.0.join("devices.json");
        std::fs::remove_file(&file).unwrap();
        std::fs::create_dir(&file).unwrap();

        // Nobody waits for this one.
        let add = devices.add_or_update(tv("b", "10.0.0.2"));
        assert!(add.now_or_never().is_none());
        // This one waits for the first to end, and gets its own error.
        assert!(devices.add_or_update(tv("c", "10.0.0.3")).await.is_err());

        let lines = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
        let logged = lines.matches("the devices could not be stored").count();
        assert_eq!(logged, 1, "{lines}");
        assert_eq!(devices.all(), [tv("a", "10.0.0.1")]);
    }

    #[tokio::test]
    async fn a_late_reader_gets_the_differences_to_the_current_list() {
        let dir = TestDir::new();
        let devices = open(&dir).await;
        devices.add_or_update(tv("a", "10.0.0.1")).await.unwrap();
        devices.add_or_update(tv("b", "10.0.0.2")).await.unwrap();
        let mut changes = devices.changes();
        assert_eq!(
            next(&mut changes).await,
            DeviceChange::Added(tv("a", "10.0.0.1"))
        );

        // Before the reader looks again: b is never seen, c comes and goes, a changes.
        devices.remove("b").await.unwrap();
        devices.add_or_update(tv("c", "10.0.0.3")).await.unwrap();
        devices.remove("c").await.unwrap();
        devices.add_or_update(tv("a", "10.0.0.9")).await.unwrap();
        devices.add_or_update(tv("d", "10.0.0.4")).await.unwrap();
        assert_eq!(
            next(&mut changes).await,
            DeviceChange::Updated {
                old: tv("a", "10.0.0.1"),
                new: tv("a", "10.0.0.9")
            }
        );
        assert_eq!(
            next(&mut changes).await,
            DeviceChange::Added(tv("d", "10.0.0.4"))
        );

        // A reset: removed first, then what is new.
        devices.clear().await.unwrap();
        devices.add_or_update(tv("e", "10.0.0.5")).await.unwrap();
        assert_eq!(
            next(&mut changes).await,
            DeviceChange::Removed(tv("a", "10.0.0.9"))
        );
        assert_eq!(
            next(&mut changes).await,
            DeviceChange::Removed(tv("d", "10.0.0.4"))
        );
        assert_eq!(
            next(&mut changes).await,
            DeviceChange::Added(tv("e", "10.0.0.5"))
        );

        drop(devices);
        assert_eq!(changes.next().await, None);
    }
}
