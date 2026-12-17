//! The cache of artwork: image files, and an index of them in memory.
//!
//! A file is named `<name>-<size>.jpg` or `.png`. The index is read from the directory at the
//! first use. Without a usable directory, or with the size 0, the index holds the bytes.

use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::SystemTime;

use bytes::Bytes;
use tokio::sync::OnceCell;
use tracing::{debug, warn};

use super::delivery::Size;
use super::image::{Image, ImageFormat};

/// How many bytes of images are kept in memory without a usable directory.
pub(crate) const MEMORY_LIMIT: u64 = 8 * 1024 * 1024;

pub(crate) struct Cache {
    /// `None`: images are kept in memory.
    dir: Option<PathBuf>,
    index: Mutex<Index>,
    /// Held from making room until the image is written: together, writes would exceed the limit.
    writing: tokio::sync::Mutex<()>,
    /// The directory was read.
    ready: OnceCell<()>,
    /// Writes that fail as on a full disk, for tests.
    #[cfg(test)]
    pub(crate) failing_writes: Mutex<usize>,
}

struct Index {
    entries: HashMap<String, Entry>,
    /// The bytes of all entries.
    total: u64,
    /// The most bytes of all entries.
    limit: u64,
    /// The entries hold the bytes: there is no usable directory.
    memory: bool,
}

struct Entry {
    len: u64,
    /// The last use: the modification time of the file.
    used: SystemTime,
    format: ImageFormat,
    /// The bytes, if the images are kept in memory.
    data: Option<Bytes>,
}

/// How much room is to be made.
#[derive(Clone, Copy)]
enum Need {
    /// Enough for an image of this length within the limit.
    Limit(u64),
    /// At least this many bytes, whatever the limit.
    Free(u64),
}

impl Cache {
    /// A cache in `dir`, with at most `limit` bytes. Without a directory, or with the limit 0,
    /// the images are kept in memory. Nothing is read or written yet.
    pub(crate) fn new(dir: Option<PathBuf>, limit: u64) -> Self {
        let dir = dir.filter(|_| limit > 0);
        let memory = dir.is_none();
        Self {
            dir,
            index: Mutex::new(Index {
                entries: HashMap::new(),
                total: 0,
                limit: if memory { MEMORY_LIMIT } else { limit },
                memory,
            }),
            writing: tokio::sync::Mutex::default(),
            ready: OnceCell::new(),
            #[cfg(test)]
            failing_writes: Mutex::default(),
        }
    }

    fn index(&self) -> MutexGuard<'_, Index> {
        // The index stays consistent: no code that changes it can panic.
        self.index.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Reads the directory once, and applies the limit to what is there. A directory that
    /// cannot be read or written makes the cache one in memory, with a warning.
    async fn ready(&self) {
        self.ready
            .get_or_init(|| async {
                let Some(dir) = self.dir.clone() else {
                    return;
                };
                let scanned = tokio::task::spawn_blocking(move || scan(&dir)).await;
                match scanned {
                    Ok(Ok(entries)) => {
                        {
                            let mut index = self.index();
                            index.total = entries.values().map(|entry| entry.len).sum();
                            index.entries = entries;
                        }
                        // The limit may be lower than the last time.
                        self.make_room("", Need::Limit(0), &HashSet::new()).await;
                    }
                    failed => {
                        let error = match failed {
                            Ok(Err(error)) => error.to_string(),
                            _ => "the directory cannot be read".to_owned(),
                        };
                        warn!(
                            dir = %self.dir.as_deref().unwrap_or(Path::new("")).display(),
                            error,
                            "the artwork cache cannot use its directory: at most 8 MiB of artwork are kept in memory"
                        );
                        let mut index = self.index();
                        index.memory = true;
                        index.limit = MEMORY_LIMIT;
                    }
                }
            })
            .await;
    }

    /// Whether the image is in the cache.
    pub(crate) async fn contains(&self, stem: &str) -> bool {
        self.ready().await;
        self.index().entries.contains_key(stem)
    }

    /// The image, if it is in the cache. A use: it is the last one to be removed to make
    /// room. A damaged file is removed.
    pub(crate) async fn get(&self, stem: &str) -> Option<Image> {
        self.ready().await;
        let (len, format, data) = {
            let mut index = self.index();
            let entry = index.entries.get_mut(stem)?;
            entry.used = SystemTime::now();
            (entry.len, entry.format, entry.data.clone())
        };
        if let Some(data) = data {
            return Image::from_bytes(data).ok();
        }
        let path = self.path(stem, format)?;
        let read = tokio::task::spawn_blocking(move || {
            let bytes = fs::read(&path)?;
            // The time of the last use; a file that cannot be touched is used anyway.
            let touch = File::options().write(true).open(&path);
            let _ = touch.and_then(|file| file.set_modified(SystemTime::now()));
            Ok::<_, io::Error>(bytes)
        });
        match read.await {
            Ok(Ok(bytes)) => {
                if bytes.len() as u64 == len
                    && let Ok(image) = Image::from_bytes(bytes)
                    && image.format() == format
                {
                    return Some(image);
                }
            }
            Ok(Err(error)) if error.kind() == io::ErrorKind::NotFound => {}
            // Such as too many open files: the image is there, and may be read the next time.
            Ok(Err(error)) => {
                warn!(%error, "cannot read artwork from the cache");
                return None;
            }
            Err(_) => return None,
        }
        debug!(stem, "an artwork file is damaged or gone: it is removed");
        self.remove_entries(vec![stem.to_owned()]).await;
        None
    }

    /// Keeps an image if there is room for it: images not used for the longest time are
    /// removed first, except those of the `protected` names and those that cannot be removed.
    /// If the disk or a quota is full, room is made once more and writing tried again. Returns
    /// whether the image is kept; if not, a warning is logged.
    pub(crate) async fn put(&self, stem: &str, image: &Image, protected: &HashSet<String>) -> bool {
        self.ready().await;
        let _writing = self.writing.lock().await;
        let len = image.bytes().len() as u64;
        if !self.make_room(stem, Need::Limit(len), protected).await {
            warn!("there is no room for artwork in the cache: it is not kept");
            return false;
        }
        let error = match self.write(stem, image).await {
            Ok(()) => return true,
            Err(error) if no_space(&error) => {
                self.make_room(stem, Need::Free(len), protected).await;
                match self.write(stem, image).await {
                    Ok(()) => return true,
                    Err(error) => error,
                }
            }
            Err(error) => error,
        };
        warn!(%error, "cannot write artwork to the cache: it is not kept");
        false
    }

    /// Removes the images whose stems start with `prefix`, or all. Fails if a file cannot be
    /// removed.
    pub(crate) async fn remove(&self, prefix: Option<&str>) -> Result<(), io::Error> {
        self.ready().await;
        // After an image that is being written, which is then removed as well.
        let _writing = self.writing.lock().await;
        let stems: Vec<String> = {
            let index = self.index();
            let stems = index.entries.keys();
            let matching =
                stems.filter(|stem| prefix.is_none_or(|prefix| stem.starts_with(prefix)));
            matching.cloned().collect()
        };
        let count = stems.len();
        let (removed, _) = self.remove_entries(stems).await;
        if removed < count {
            let kept = count - removed;
            return Err(io::Error::other(format!("{kept} files cannot be removed")));
        }
        Ok(())
    }

    /// Removes images, the least recently used first, until `need` is met. Returns whether it
    /// is.
    async fn make_room(&self, stem: &str, need: Need, protected: &HashSet<String>) -> bool {
        let mut tried = HashSet::new();
        let mut freed = 0;
        loop {
            let victims = {
                let index = self.index();
                let missing = match need {
                    Need::Limit(len) if len > index.limit => return false,
                    Need::Limit(len) => {
                        let replaced = index.entries.get(stem).map_or(0, |entry| entry.len);
                        (index.total - replaced + len).saturating_sub(index.limit)
                    }
                    Need::Free(len) => len.saturating_sub(freed),
                };
                if missing == 0 {
                    return true;
                }
                let mut candidates: Vec<(&String, &Entry)> = index
                    .entries
                    .iter()
                    .filter(|(other, _)| {
                        *other != stem
                            && !tried.contains(*other)
                            && !protected.contains(name_of(other))
                    })
                    .collect();
                candidates.sort_by_key(|(_, entry)| entry.used);
                let mut sum = 0;
                let chosen = candidates.into_iter().take_while(|(_, entry)| {
                    let take = sum < missing;
                    sum += entry.len;
                    take
                });
                chosen.map(|(stem, _)| stem.clone()).collect::<Vec<_>>()
            };
            if victims.is_empty() {
                return false;
            }
            tried.extend(victims.iter().cloned());
            freed += self.remove_entries(victims).await.1;
        }
    }

    /// Removes images from the index and their files. Images whose files cannot be removed
    /// stay. Returns how many images and how many bytes were removed.
    async fn remove_entries(&self, stems: Vec<String>) -> (usize, u64) {
        let files: Vec<(String, Option<PathBuf>)> = {
            let index = self.index();
            stems
                .into_iter()
                .filter_map(|stem| {
                    let entry = index.entries.get(&stem)?;
                    let path = entry.data.is_none().then(|| self.path(&stem, entry.format));
                    Some((stem, path.flatten()))
                })
                .collect()
        };
        let removed = tokio::task::spawn_blocking(move || {
            files
                .into_iter()
                .filter(|(_, path)| match path {
                    Some(path) => match fs::remove_file(path) {
                        Ok(()) => true,
                        Err(error) => error.kind() == io::ErrorKind::NotFound,
                    },
                    None => true,
                })
                .map(|(stem, _)| stem)
                .collect::<Vec<_>>()
        })
        .await
        .unwrap_or_default();
        let mut index = self.index();
        let mut bytes = 0;
        for stem in &removed {
            if let Some(entry) = index.entries.remove(stem) {
                index.total -= entry.len;
                bytes += entry.len;
            }
        }
        (removed.len(), bytes)
    }

    /// Writes an image under a temporary name and renames it, then adds it to the index.
    async fn write(&self, stem: &str, image: &Image) -> io::Result<()> {
        #[cfg(test)]
        {
            let mut failing = self.failing_writes.lock().unwrap();
            if *failing > 0 {
                *failing -= 1;
                return Err(io::ErrorKind::StorageFull.into());
            }
        }
        let format = image.format();
        let memory = self.index().memory;
        let data = if memory {
            Some(image.bytes().clone())
        } else {
            let path = self.path(stem, format).ok_or(io::ErrorKind::InvalidInput)?;
            static TEMPORARY: AtomicU64 = AtomicU64::new(0);
            let n = TEMPORARY.fetch_add(1, Ordering::Relaxed);
            let temporary = path.with_file_name(format!(".{stem}.{n}.tmp"));
            let bytes = image.bytes().clone();
            tokio::task::spawn_blocking(move || {
                let written =
                    fs::write(&temporary, &bytes).and_then(|()| fs::rename(&temporary, &path));
                if written.is_err() {
                    let _ = fs::remove_file(&temporary);
                }
                written
            })
            .await
            .map_err(io::Error::other)??;
            None
        };
        let entry = Entry {
            len: image.bytes().len() as u64,
            used: SystemTime::now(),
            format,
            data,
        };
        let mut index = self.index();
        index.total += entry.len;
        if let Some(old) = index.entries.insert(stem.to_owned(), entry) {
            index.total -= old.len;
        }
        Ok(())
    }

    fn path(&self, stem: &str, format: ImageFormat) -> Option<PathBuf> {
        let extension = extension(format)?;
        Some(self.dir.as_ref()?.join(format!("{stem}.{extension}")))
    }
}

/// The name of the image of a file: the stem without its size.
fn name_of(stem: &str) -> &str {
    stem.rsplit_once('-').map_or(stem, |(name, _)| name)
}

fn extension(format: ImageFormat) -> Option<&'static str> {
    match format {
        ImageFormat::Jpeg => Some("jpg"),
        ImageFormat::Png => Some("png"),
        _ => None,
    }
}

/// Whether the library names an image like this: 32 hex digits for the key, after those of
/// the scope if there is one, and a size.
fn is_ours(stem: &str) -> bool {
    let Some((name, size)) = stem.rsplit_once('-') else {
        return false;
    };
    let hex = |part: &str| {
        part.len() == 32 && part.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    };
    Size::parse(size).is_some() && name.splitn(2, '-').all(hex)
}

/// Whether writing failed because the disk or a quota is full.
fn no_space(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded
    )
}

/// Reads the images of the directory, and removes empty and temporary ones. Files the library
/// did not name are left alone. Fails if the directory cannot be created, read or written.
fn scan(dir: &Path) -> io::Result<HashMap<String, Entry>> {
    fs::create_dir_all(dir)?;
    let probe = dir.join(".probe.tmp");
    fs::write(&probe, b"")?;
    fs::remove_file(&probe)?;
    let mut entries = HashMap::new();
    for file in fs::read_dir(dir)? {
        let Ok(file) = file else { continue };
        let path = file.path();
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        // `.<stem>.<number>.tmp`
        if let Some(temporary) = name.strip_prefix('.')
            && let Some(temporary) = temporary.strip_suffix(".tmp")
        {
            if let Some((stem, _)) = temporary.split_once('.')
                && is_ours(stem)
            {
                let _ = fs::remove_file(&path);
            }
            continue;
        }
        let Some((stem, format)) = name.rsplit_once('.').and_then(|(stem, extension)| {
            let format = match extension {
                "jpg" => ImageFormat::Jpeg,
                "png" => ImageFormat::Png,
                _ => return None,
            };
            is_ours(stem).then(|| (stem.to_owned(), format))
        }) else {
            continue;
        };
        let Ok(metadata) = file.metadata() else {
            continue;
        };
        if !metadata.is_file() {
            continue;
        }
        if metadata.len() == 0 {
            let _ = fs::remove_file(&path);
            continue;
        }
        let entry = Entry {
            len: metadata.len(),
            used: metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH),
            format,
            data: None,
        };
        entries.insert(stem, entry);
    }
    Ok(entries)
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::atomic::AtomicU32;
    use std::time::Duration;

    use super::*;
    use crate::artwork::image::tests::jpeg;

    /// A directory of its own for a test, removed at the end.
    pub(crate) struct TestDir(pub(crate) PathBuf);

    impl TestDir {
        pub(crate) fn new() -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let name = format!(
                "ucr-integration-artwork-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            );
            Self(std::env::temp_dir().join(name))
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o755));
            }
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// An image of 40 x 40 pixels: all have the same length.
    fn image() -> Image {
        Image::from_bytes(jpeg(40, 40)).unwrap()
    }

    fn len() -> u64 {
        image().bytes().len() as u64
    }

    fn none() -> HashSet<String> {
        HashSet::new()
    }

    /// A stem as the library makes it, from one hex digit.
    fn stem(digit: char) -> String {
        format!("{}-normal", digit.to_string().repeat(32))
    }

    /// Gives the images of the stems the times of their last use in this order, one second
    /// apart. The file system of a CI runner can give files written within a few milliseconds
    /// the same time, and a restart orders images by that time.
    fn used_in_order(dir: &Path, stems: &[String]) {
        for (n, stem) in stems.iter().enumerate() {
            let used = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000 + n as u64);
            let file = File::options()
                .write(true)
                .open(dir.join(format!("{stem}.jpg")));
            file.unwrap().set_modified(used).unwrap();
        }
    }

    fn files(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    #[tokio::test]
    async fn images_are_found_again_after_a_restart() {
        let dir = TestDir::new();
        let cache = Cache::new(Some(dir.0.clone()), 1_000_000);
        assert!(cache.put(&stem('a'), &image(), &none()).await);
        assert_eq!(cache.get(&stem('a')).await, Some(image()));
        assert_eq!(files(&dir.0), [stem('a') + ".jpg"]);

        let restarted = Cache::new(Some(dir.0.clone()), 1_000_000);
        assert!(restarted.contains(&stem('a')).await);
        assert_eq!(restarted.get(&stem('a')).await, Some(image()));
        assert_eq!(restarted.get(&stem('b')).await, None);
    }

    #[tokio::test]
    async fn the_least_recently_used_images_make_room() {
        let dir = TestDir::new();
        let cache = Cache::new(Some(dir.0.clone()), len() * 5 / 2);
        assert!(cache.put("a-normal", &image(), &none()).await);
        assert!(cache.put("b-normal", &image(), &none()).await);
        // A use of `a`: `b` is the oldest now.
        assert!(cache.get("a-normal").await.is_some());
        assert!(cache.put("c-normal", &image(), &none()).await);
        assert_eq!(files(&dir.0), ["a-normal.jpg", "c-normal.jpg"]);

        // An image larger than the limit is never kept.
        let small = Cache::new(Some(dir.0.clone()), len() - 1);
        assert!(!small.put("d-normal", &image(), &none()).await);
    }

    #[tokio::test]
    async fn images_in_use_or_that_cannot_be_removed_are_skipped() {
        let dir = TestDir::new();
        let cache = Cache::new(Some(dir.0.clone()), len() * 5 / 2);
        assert!(cache.put("old-normal", &image(), &none()).await);
        assert!(cache.put("b-normal", &image(), &none()).await);
        let in_use = HashSet::from(["old".to_owned()]);
        assert!(cache.put("c-normal", &image(), &in_use).await);
        assert_eq!(files(&dir.0), ["c-normal.jpg", "old-normal.jpg"]);

        // A file that cannot be removed: a directory in its place.
        let path = dir.0.join("c-normal.jpg");
        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();
        fs::write(path.join("x"), b"x").unwrap();
        assert!(cache.put("d-normal", &image(), &none()).await);
        assert_eq!(files(&dir.0), ["c-normal.jpg", "d-normal.jpg"]);

        // Only images in use, or that cannot be removed, are left.
        let in_use = HashSet::from(["d".to_owned()]);
        assert!(!cache.put("e-normal", &image(), &in_use).await);
        assert!(!cache.contains("e-normal").await);
    }

    #[tokio::test]
    async fn a_full_disk_makes_room_once_more() {
        let dir = TestDir::new();
        let cache = Cache::new(Some(dir.0.clone()), 1_000_000);
        assert!(cache.put("a-normal", &image(), &none()).await);
        assert!(cache.put("b-normal", &image(), &none()).await);

        // The first try fails: the oldest image is removed, and the second try works.
        *cache.failing_writes.lock().unwrap() = 1;
        assert!(cache.put("c-normal", &image(), &none()).await);
        assert_eq!(files(&dir.0), ["b-normal.jpg", "c-normal.jpg"]);

        // Both tries fail: the image is not kept.
        *cache.failing_writes.lock().unwrap() = 2;
        assert!(!cache.put("d-normal", &image(), &none()).await);
        assert_eq!(files(&dir.0), ["c-normal.jpg"]);
        assert!(!cache.contains("d-normal").await);
    }

    #[tokio::test]
    async fn a_lowered_limit_applies_at_the_first_write() {
        let dir = TestDir::new();
        let cache = Cache::new(Some(dir.0.clone()), 1_000_000);
        let stems = ['a', 'b', 'c', 'd'].map(stem);
        for stem in &stems {
            assert!(cache.put(stem, &image(), &none()).await);
        }
        used_in_order(&dir.0, &stems);
        let restarted = Cache::new(Some(dir.0.clone()), len() * 2);
        assert!(restarted.put(&stem('e'), &image(), &none()).await);
        assert_eq!(files(&dir.0), [stem('d') + ".jpg", stem('e') + ".jpg"]);
    }

    #[tokio::test]
    async fn a_lowered_limit_applies_at_the_first_use() {
        let dir = TestDir::new();
        let cache = Cache::new(Some(dir.0.clone()), 1_000_000);
        let stems = ['a', 'b', 'c', 'd'].map(stem);
        for stem in &stems {
            assert!(cache.put(stem, &image(), &none()).await);
        }
        used_in_order(&dir.0, &stems);
        let restarted = Cache::new(Some(dir.0.clone()), len() * 2);
        assert!(restarted.contains(&stem('d')).await);
        assert_eq!(files(&dir.0), [stem('c') + ".jpg", stem('d') + ".jpg"]);
    }

    #[tokio::test]
    async fn images_written_at_the_same_time_stay_within_the_limit() {
        let dir = TestDir::new();
        let cache = Cache::new(Some(dir.0.clone()), len() * 5 / 2);
        let image = image();
        let none = none();
        let stems = ["a-normal", "b-normal", "c-normal", "d-normal", "e-normal"];
        let puts = stems.map(|stem| cache.put(stem, &image, &none));
        futures_util::future::join_all(puts).await;
        assert_eq!(files(&dir.0).len(), 2);
    }

    #[tokio::test]
    async fn without_a_directory_images_are_kept_in_memory() {
        // The size 0.
        let dir = TestDir::new();
        let cache = Cache::new(Some(dir.0.clone()), 0);
        assert!(cache.put("a-normal", &image(), &none()).await);
        assert_eq!(cache.get("a-normal").await, Some(image()));
        assert!(!dir.0.exists());

        // Full at 8 MiB: the oldest makes room, unless it is in use.
        let image = Image::from_bytes(super::super::image::tests::noise(200, 200)).unwrap();
        let count = MEMORY_LIMIT / image.bytes().len() as u64;
        let cache = Cache::new(None, 1);
        for n in 0..count {
            assert!(cache.put(&format!("{n}-normal"), &image, &none()).await);
        }
        assert!(cache.put("new-normal", &image, &none()).await);
        assert!(!cache.contains("0-normal").await);
        let all: HashSet<String> = (0..=count)
            .map(|n| n.to_string())
            .chain(["new".into()])
            .collect();
        assert!(!cache.put("other-normal", &image, &all).await);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_read_only_directory_keeps_images_in_memory() {
        use std::os::unix::fs::PermissionsExt;
        let dir = TestDir::new();
        fs::create_dir_all(&dir.0).unwrap();
        fs::set_permissions(&dir.0, fs::Permissions::from_mode(0o555)).unwrap();
        let cache = Cache::new(Some(dir.0.clone()), 1_000_000);
        assert!(cache.put("a-normal", &image(), &none()).await);
        assert_eq!(cache.get("a-normal").await, Some(image()));
        assert!(files(&dir.0).is_empty());
    }

    #[tokio::test]
    async fn leftovers_and_damaged_files_are_removed() {
        let dir = TestDir::new();
        fs::create_dir_all(&dir.0).unwrap();
        let file = |digit| stem(digit) + ".jpg";
        fs::write(dir.0.join(format!(".{}.3.tmp", stem('a'))), b"half").unwrap();
        fs::write(dir.0.join(file('b')), b"").unwrap();
        fs::write(dir.0.join(file('c')), b"not an image").unwrap();
        // Files of the driver are left alone, whatever happens.
        let others = [".a.3.tmp", "default-cover.png", "other.txt"];
        for name in others {
            fs::write(dir.0.join(name), b"").unwrap();
        }
        let others = others.map(str::to_owned).to_vec();
        let cache = Cache::new(Some(dir.0.clone()), 1_000_000);
        assert!(!cache.contains(&stem('b')).await);
        assert_eq!(files(&dir.0).len(), others.len() + 1);
        assert_eq!(cache.get(&stem('c')).await, None);
        assert_eq!(files(&dir.0), others);

        // A file that changed its length.
        assert!(cache.put(&stem('d'), &image(), &none()).await);
        fs::write(dir.0.join(file('d')), &image().bytes()[..100]).unwrap();
        assert_eq!(cache.get(&stem('d')).await, None);
        cache.remove(None).await.unwrap();
        assert_eq!(files(&dir.0), others);
    }

    #[tokio::test]
    async fn the_images_of_a_scope_are_removed_after_a_restart() {
        let dir = TestDir::new();
        let cache = Cache::new(Some(dir.0.clone()), 1_000_000);
        let scoped =
            |scope: char, digit| format!("{}-{}", scope.to_string().repeat(32), stem(digit));
        let small = scoped('1', 'a').replace("normal", "small");
        for stem in [scoped('1', 'a'), small, scoped('2', 'a'), stem('b')] {
            assert!(cache.put(&stem, &image(), &none()).await);
        }
        let restarted = Cache::new(Some(dir.0.clone()), 1_000_000);
        let scope = format!("{}-", "1".repeat(32));
        restarted.remove(Some(&scope)).await.unwrap();
        let left = [scoped('2', 'a') + ".jpg", stem('b') + ".jpg"];
        assert_eq!(files(&dir.0), left);
        restarted.remove(None).await.unwrap();
        assert!(files(&dir.0).is_empty());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn an_image_that_cannot_be_read_for_a_moment_is_kept() {
        use std::os::unix::fs::PermissionsExt;
        let dir = TestDir::new();
        let cache = Cache::new(Some(dir.0.clone()), 1_000_000);
        assert!(cache.put("a-normal", &image(), &none()).await);
        let path = dir.0.join("a-normal.jpg");
        let mode = |mode| fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
        mode(0o000);
        // As root every file can be read.
        if fs::read(&path).is_err() {
            assert_eq!(cache.get("a-normal").await, None);
        }
        mode(0o644);
        assert_eq!(cache.get("a-normal").await, Some(image()));
    }
}
