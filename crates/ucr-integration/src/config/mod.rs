//! Where a driver keeps its configuration.

mod devices;

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::marker::PhantomData;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde::de::DeserializeOwned;
use tracing::warn;

pub use self::devices::{DeviceChange, DeviceChanges, DeviceConfig, DeviceStore};

/// The directory for the configuration of the driver: the environment variable
/// `UC_CONFIG_HOME`, which the Remote sets for a driver it runs, or else the current directory.
///
/// On the Remote, this directory and [`data_dir`] are the only ones a driver can write to, and
/// they are kept when the driver is updated.
pub fn config_dir() -> PathBuf {
    dir("UC_CONFIG_HOME").unwrap_or_else(|| PathBuf::from("."))
}

/// The directory for other data of the driver, such as caches: the environment variable
/// `UC_DATA_HOME`, or else [`config_dir`].
pub fn data_dir() -> PathBuf {
    dir("UC_DATA_HOME").unwrap_or_else(config_dir)
}

fn dir(variable: &str) -> Option<PathBuf> {
    let value = std::env::var_os(variable)?;
    (!value.is_empty()).then(|| PathBuf::from(value))
}

/// Why a configuration could not be loaded or stored.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ConfigError {
    /// The file could not be read or written.
    #[error("cannot access {path}: {source}")]
    Io {
        /// The file.
        path: PathBuf,
        /// The error of the operating system.
        #[source]
        source: io::Error,
    },
    /// The file is not JSON of the expected shape.
    ///
    /// It names where the problem is, not what was found there: the content may contain
    /// credentials, and errors end up in logs.
    #[error("invalid configuration in {path}{}", location(*line, *column))]
    Format {
        /// The file.
        path: PathBuf,
        /// The line of the problem, from 1; 0 if not known.
        line: usize,
        /// The column of the problem, from 1; 0 if not known.
        column: usize,
    },
    /// The value cannot be written as JSON, such as a map whose keys are not texts. The
    /// reason comes from the type of the value, not from a file.
    #[error("cannot write {path}: {reason}")]
    Unwritable {
        /// The file.
        path: PathBuf,
        /// Why the value cannot be written, as `serde_json` says it.
        reason: String,
    },
}

/// Where in a file a problem is, for the message of [`ConfigError::Format`].
fn location(line: usize, column: usize) -> String {
    if line == 0 {
        String::new()
    } else {
        format!(" at line {line}, column {column}")
    }
}

/// A value kept as a JSON file, such as the devices and credentials of a driver.
///
/// ```no_run
/// use serde::{Deserialize, Serialize};
/// use ucr_integration::config::ConfigStore;
///
/// #[derive(Default, Serialize, Deserialize)]
/// struct Config {
///     #[serde(default)]
///     devices: Vec<Device>,
/// }
///
/// #[derive(Serialize, Deserialize)]
/// struct Device {
///     id: String,
///     address: String,
/// }
///
/// # async fn example() -> Result<(), ucr_integration::config::ConfigError> {
/// // `config.json` in the configuration directory.
/// let store = ConfigStore::<Config>::new("config.json");
/// let mut config = store.load().await?.unwrap_or_default();
/// config.devices.push(Device { id: "hub-1".into(), address: "10.0.0.5".into() });
/// store.store(&config).await?;
/// # Ok(())
/// # }
/// ```
///
/// [`store`](Self::store) replaces the file as a whole: after a crash or a power loss the file
/// has the old or the new content, never a part of it.
///
/// A store keeps nothing in memory and does not lock: let one task own the configuration of a
/// driver. To read a file of an older version of the driver, give new fields a
/// `#[serde(default)]`.
#[derive(Debug, Clone)]
pub struct ConfigStore<T> {
    path: PathBuf,
    value: PhantomData<fn() -> T>,
}

impl<T> ConfigStore<T>
where
    T: Serialize + DeserializeOwned + Send + 'static,
{
    /// A store for the file with the given name in the [configuration directory](config_dir).
    pub fn new(file_name: impl AsRef<Path>) -> Self {
        Self::at(config_dir().join(file_name))
    }

    /// A store for the file at the given path.
    pub fn at(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            value: PhantomData,
        }
    }

    /// The file of the store.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Loads the value. Returns `None` if nothing was stored yet.
    ///
    /// # Errors
    ///
    /// [`ConfigError::Io`] if the file exists and cannot be read, [`ConfigError::Format`] if
    /// its content is not a value of the type.
    pub async fn load(&self) -> Result<Option<T>, ConfigError> {
        self.blocking(|path| {
            let content = match fs::read(path) {
                Ok(content) => content,
                Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
                Err(source) => return Err(io_error(path, source)),
            };
            let value = serde_json::from_slice(&content);
            value.map(Some).map_err(|source| format_error(path, source))
        })
        .await
    }

    /// Stores the value, replacing what was stored before. The directory of the file is
    /// created if it does not exist. On Unix only the user of the driver can read the file.
    ///
    /// # Errors
    ///
    /// [`ConfigError::Io`] if the file cannot be written, [`ConfigError::Unwritable`] if the
    /// value cannot be written as JSON; what was stored before is then still there. Once the new content has replaced the file, the store succeeds.
    pub async fn store(&self, value: &T) -> Result<(), ConfigError> {
        let content = serde_json::to_vec_pretty(value);
        let content = content.map_err(|source| ConfigError::Unwritable {
            path: self.path.clone(),
            reason: source.to_string(),
        })?;
        self.blocking(move |path| write_atomic(path, &content).map_err(|e| io_error(path, e)))
            .await
    }

    /// Removes what was stored. Does nothing if nothing was stored.
    ///
    /// # Errors
    ///
    /// [`ConfigError::Io`] if the file exists and cannot be removed.
    pub async fn remove(&self) -> Result<(), ConfigError> {
        self.blocking(|path| match fs::remove_file(path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(io_error(path, error)),
            _ => Ok(()),
        })
        .await
    }

    /// Runs file operations where they do not hold up the asynchronous tasks.
    async fn blocking<R: Send + 'static>(
        &self,
        operation: impl FnOnce(&Path) -> Result<R, ConfigError> + Send + 'static,
    ) -> Result<R, ConfigError> {
        let path = self.path.clone();
        let done = tokio::task::spawn_blocking(move || operation(&path)).await;
        // The operation does not panic; a failed join means the runtime is shutting down.
        done.unwrap_or_else(|error| Err(io_error(&self.path, io::Error::other(error))))
    }
}

fn io_error(path: &Path, source: io::Error) -> ConfigError {
    let path = path.to_owned();
    ConfigError::Io { path, source }
}

fn format_error(path: &Path, source: serde_json::Error) -> ConfigError {
    let path = path.to_owned();
    let (line, column) = (source.line(), source.column());
    ConfigError::Format { path, line, column }
}

/// Writes a file so that it has its old or its new content at any moment: the content goes to
/// a temporary file next to it, which then replaces the file.
fn write_atomic(path: &Path, content: &[u8]) -> io::Result<()> {
    let dir = path.parent().filter(|dir| !dir.as_os_str().is_empty());
    let dir = dir.unwrap_or(Path::new("."));
    fs::create_dir_all(dir)?;

    let mut temporary = path.as_os_str().to_owned();
    temporary.push(".tmp");
    // A leftover of an interrupted store would keep its mode: a new file gets the one below.
    match fs::remove_file(&temporary) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        // The configuration may contain credentials.
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&temporary)?;
    file.write_all(content)?;
    // The content must be on disk before the rename makes it the file.
    file.sync_all()?;
    drop(file);
    fs::rename(&temporary, path)?;
    // And the rename itself, which is an entry of the directory. The new content is in place
    // already, so a failure here is no failure of the store.
    #[cfg(unix)]
    if let Err(error) = File::open(dir).and_then(|dir| dir.sync_all()) {
        warn!(dir = %dir.display(), %error, "the configuration directory could not be synced");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};

    use serde::Deserialize;

    use super::*;

    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    struct Config {
        address: String,
        #[serde(default)]
        port: u16,
    }

    fn config() -> Config {
        Config {
            address: "10.0.0.5".into(),
            port: 8080,
        }
    }

    /// A directory of its own for a test, removed at the end.
    pub(super) struct TestDir(pub(super) PathBuf);

    impl TestDir {
        pub(super) fn new() -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let name = format!(
                "ucr-integration-test-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            );
            let dir = std::env::temp_dir().join(name);
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn store(&self) -> ConfigStore<Config> {
            ConfigStore::at(self.0.join("config.json"))
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[tokio::test]
    async fn a_stored_value_is_loaded_again() {
        let dir = TestDir::new();
        let store = dir.store();
        assert_eq!(store.path(), dir.0.join("config.json"));

        assert_eq!(store.load().await.unwrap(), None);
        store.store(&config()).await.unwrap();
        // Another store for the same file, as after a restart.
        assert_eq!(dir.store().load().await.unwrap(), Some(config()));

        let changed = Config {
            port: 9090,
            ..config()
        };
        store.store(&changed).await.unwrap();
        assert_eq!(store.load().await.unwrap(), Some(changed));
        // Nothing is left over.
        let files: Vec<_> = fs::read_dir(&dir.0).unwrap().collect();
        assert_eq!(files.len(), 1);
    }

    #[tokio::test]
    async fn the_file_is_readable_json() {
        let dir = TestDir::new();
        dir.store().store(&config()).await.unwrap();
        let content = fs::read_to_string(dir.store().path()).unwrap();
        assert_eq!(
            content,
            "{\n  \"address\": \"10.0.0.5\",\n  \"port\": 8080\n}"
        );

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(dir.store().path())
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
    }

    #[tokio::test]
    async fn a_file_of_an_older_version_is_read_with_defaults() {
        let dir = TestDir::new();
        fs::write(dir.store().path(), r#"{ "address": "10.0.0.5" }"#).unwrap();
        let loaded = dir.store().load().await.unwrap().unwrap();
        assert_eq!(loaded.port, 0);
    }

    #[tokio::test]
    async fn content_that_is_not_the_value_is_an_error_that_names_the_file() {
        let dir = TestDir::new();
        let store = dir.store();
        for content in ["not json", r#"{ "port": 1 }"#, "[1, 2]"] {
            fs::write(store.path(), content).unwrap();
            let error = store.load().await.unwrap_err();
            assert!(matches!(error, ConfigError::Format { .. }), "{error}");
            assert!(error.to_string().contains("config.json"), "{error}");
        }
    }

    #[tokio::test]
    async fn a_value_that_cannot_be_written_says_why() {
        let dir = TestDir::new();
        let store =
            ConfigStore::<std::collections::HashMap<(u8, u8), u8>>::at(dir.0.join("config.json"));
        let value = [((1, 2), 3)].into_iter().collect();
        let error = store.store(&value).await.unwrap_err();
        assert!(matches!(error, ConfigError::Unwritable { .. }), "{error}");
        assert!(
            error.to_string().contains("key must be a string"),
            "{error}"
        );
        assert!(!store.path().exists());
    }

    #[tokio::test]
    async fn a_format_error_does_not_quote_the_content() {
        let dir = TestDir::new();
        let store = dir.store();
        fs::write(
            store.path(),
            r#"{ "address": "10.0.0.5", "port": "secret-token" }"#,
        )
        .unwrap();
        let error = store.load().await.unwrap_err();
        let message = error.to_string();
        assert!(!message.contains("secret-token"), "{message}");
        assert!(message.ends_with("at line 1, column 47"), "{message}");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_leftover_temporary_file_does_not_keep_its_mode() {
        use std::os::unix::fs::PermissionsExt;
        let dir = TestDir::new();
        let store = dir.store();
        let temporary = dir.0.join("config.json.tmp");
        fs::write(&temporary, "{}").unwrap();
        fs::set_permissions(&temporary, fs::Permissions::from_mode(0o644)).unwrap();
        store.store(&config()).await.unwrap();
        let mode = fs::metadata(store.path()).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[tokio::test]
    async fn an_interrupted_store_leaves_the_previous_value() {
        let dir = TestDir::new();
        let store = dir.store();
        store.store(&config()).await.unwrap();
        // What a store leaves behind that was stopped before the rename.
        let temporary = dir.0.join("config.json.tmp");
        fs::write(&temporary, r#"{ "address": "half"#).unwrap();

        assert_eq!(store.load().await.unwrap(), Some(config()));
        // The next store is not disturbed by the leftover.
        store.store(&config()).await.unwrap();
        assert!(!temporary.exists());
    }

    #[tokio::test]
    async fn remove_and_missing_directories() {
        let dir = TestDir::new();
        let store = ConfigStore::<Config>::at(dir.0.join("sub/dir/config.json"));
        store.remove().await.unwrap();
        store.store(&config()).await.unwrap();
        assert_eq!(store.load().await.unwrap(), Some(config()));
        store.remove().await.unwrap();
        assert_eq!(store.load().await.unwrap(), None);
        store.remove().await.unwrap();
    }

    #[tokio::test]
    async fn a_file_that_cannot_be_written_is_an_error() {
        let dir = TestDir::new();
        // A directory where the file should be.
        let store = ConfigStore::<Config>::at(&dir.0);
        let error = store.store(&config()).await.unwrap_err();
        assert!(matches!(error, ConfigError::Io { .. }), "{error}");
        let error = store.load().await.unwrap_err();
        assert!(matches!(error, ConfigError::Io { .. }), "{error}");
    }
}
