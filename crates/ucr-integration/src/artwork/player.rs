//! The artwork of one media player, which follows the latest source.

use std::time::Duration;

use tokio::sync::watch;
use tracing::warn;

use super::{ArtworkSource, ArtworkStore};
use crate::entity::{EntityHandle, MediaPlayer, MediaPlayerUpdate};

/// How long the previous image stays while a new one loads.
const OUTDATED: Duration = Duration::from_secs(1);

/// The artwork of one media player: the latest source wins. Get it from
/// [`ArtworkStore::for_player`].
///
/// [`show`](Self::show) returns at once and reports the artwork for the player once it is
/// loaded, unless another source was shown or the artwork was cleared meanwhile: a slow image of
/// the previous track never replaces the one of the current track. If the new image is not
/// loaded within a second, or fails, the previous one is cleared; a failure is logged as a
/// warning. Dropping it ends the work for the player.
///
/// A driver that sets [`image_url`](MediaPlayerUpdate::image_url) itself calls
/// [`clear`](Self::clear) first, so that a late image does not replace it.
///
/// ```no_run
/// use ucr_integration::artwork::ArtworkStore;
/// use ucr_integration::entity::{EntityHandle, MediaPlayer};
///
/// # fn example(artwork: ArtworkStore, player: EntityHandle<MediaPlayer>, cover: Vec<u8>) {
/// let covers = artwork.for_player(&player);
/// // In the event loop of the device:
/// covers.show(cover);
/// # }
/// ```
pub struct PlayerArtwork {
    wanted: watch::Sender<Wanted>,
}

#[derive(Clone)]
enum Wanted {
    Nothing,
    Show { name: String, source: ArtworkSource },
    Clear,
}

impl PlayerArtwork {
    pub(crate) fn new(store: ArtworkStore, player: EntityHandle<MediaPlayer>) -> Self {
        let (wanted, receiver) = watch::channel(Wanted::Nothing);
        match tokio::runtime::Handle::try_current() {
            Ok(runtime) => drop(runtime.spawn(follow(store, player, receiver))),
            Err(_) => warn!("artwork of a media player needs a Tokio runtime: it is not shown"),
        }
        Self { wanted }
    }

    /// Shows the artwork of a source for the player, once it is loaded. Showing the source
    /// that is already shown or being loaded does nothing. No I/O.
    pub fn show(&self, source: impl Into<ArtworkSource>) {
        let source = source.into();
        let name = self.store_name(&source);
        self.wanted.send_if_modified(|wanted| {
            if matches!(wanted, Wanted::Show { name: shown, .. } if *shown == name) {
                return false;
            }
            *wanted = Wanted::Show { name, source };
            true
        });
    }

    /// Clears the image attributes of the player and ends a load that runs for it. No I/O.
    pub fn clear(&self) {
        self.wanted.send_if_modified(|wanted| {
            if matches!(wanted, Wanted::Clear) {
                return false;
            }
            *wanted = Wanted::Clear;
            true
        });
    }

    fn store_name(&self, source: &ArtworkSource) -> String {
        // The name only depends on the keys: no store is needed to compare sources.
        let keys = source.items.iter().map(|item| item.key.as_str());
        super::source::name(None, keys)
    }
}

impl std::fmt::Debug for PlayerArtwork {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PlayerArtwork").finish_non_exhaustive()
    }
}

/// Reports the artwork that is wanted for the player, until the [`PlayerArtwork`] is dropped
/// or the driver stops.
async fn follow(
    store: ArtworkStore,
    player: EntityHandle<MediaPlayer>,
    mut wanted: watch::Receiver<Wanted>,
) {
    let clear = || player.update(MediaPlayerUpdate::new().clear_images());
    // A change arrived while the one before was handled.
    let mut changed = false;
    loop {
        if !changed && wanted.changed().await.is_err() {
            return;
        }
        changed = false;
        let current = wanted.borrow_and_update().clone();
        let source = match current {
            Wanted::Nothing => continue,
            Wanted::Clear => {
                if clear().await.is_err() {
                    return;
                }
                continue;
            }
            Wanted::Show { source, .. } => source,
        };
        let describe = source.items.first().map(|item| item.describe());
        let load = store.load(source);
        tokio::pin!(load);
        let outdated = tokio::time::sleep(OUTDATED);
        tokio::pin!(outdated);
        let mut cleared = false;
        let reported = loop {
            tokio::select! {
                loaded = &mut load => match loaded {
                    Ok(artwork) => break player.update(MediaPlayerUpdate::new().artwork(&artwork)).await,
                    Err(error) => {
                        warn!(source = describe, %error, "the artwork of a media player cannot be loaded");
                        break if cleared { Ok(()) } else { clear().await };
                    }
                },
                () = &mut outdated, if !cleared => {
                    cleared = true;
                    if clear().await.is_err() {
                        return;
                    }
                }
                next = wanted.changed() => {
                    if next.is_err() {
                        return;
                    }
                    changed = true;
                    break Ok(());
                }
            }
        };
        if reported.is_err() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Map, Value, json};
    use tokio::time::{Instant, sleep};

    use super::*;
    use crate::artwork::image::hold_decoding;
    use crate::artwork::image::tests::jpeg;
    use crate::artwork::{Artwork, ArtworkStore};
    use crate::entity::ReportedUpdates;

    /// The next update of the player; waits for it.
    async fn next(updates: &mut ReportedUpdates) -> Map<String, Value> {
        loop {
            if let Some(update) = updates.next() {
                return update;
            }
            sleep(Duration::from_millis(10)).await;
        }
    }

    /// Waits a while and returns whether the player got no update.
    async fn quiet(updates: &mut ReportedUpdates) -> bool {
        sleep(Duration::from_secs(20)).await;
        updates.next().is_none()
    }

    fn shown(artwork: &Artwork) -> Map<String, Value> {
        let attributes = artwork.player_attributes().into_iter();
        attributes
            .map(|(name, value)| (name.to_owned(), value))
            .collect()
    }

    fn cleared() -> Map<String, Value> {
        let cleared = json!({
            "media_image_url": null, "media_image_url_small": null,
            "media_image_url_medium": null, "media_image_url_large": null,
        });
        cleared.as_object().unwrap().clone()
    }

    /// A store with the artwork of `a` and `b` loaded, and a player.
    async fn setup() -> (ArtworkStore, Artwork, PlayerArtwork, ReportedUpdates) {
        let store = ArtworkStore::detached();
        let cached = store.load(jpeg(10, 10)).await.unwrap();
        let (player, updates) = EntityHandle::<MediaPlayer>::for_test("mp");
        let covers = store.for_player(&player);
        (store, cached, covers, updates)
    }

    #[tokio::test(start_paused = true)]
    async fn the_latest_source_wins() {
        let (_store, cached, covers, mut updates) = setup().await;
        covers.show(jpeg(10, 10));
        assert_eq!(next(&mut updates).await, shown(&cached));
        // The same source again does nothing.
        covers.show(jpeg(10, 10));
        assert!(quiet(&mut updates).await);

        // A slow image, then one in the cache: only the second is shown.
        let decoding = hold_decoding().await;
        covers.show(jpeg(20, 20));
        sleep(Duration::from_millis(100)).await;
        covers.show(jpeg(10, 10));
        // Reported again: the library sends nothing for the same value. Then the slow one
        // loads, and is not shown.
        assert_eq!(next(&mut updates).await, shown(&cached));
        drop(decoding);
        assert!(quiet(&mut updates).await);
    }

    #[tokio::test(start_paused = true)]
    async fn an_outdated_image_is_cleared_after_a_second() {
        let (store, cached, covers, mut updates) = setup().await;
        covers.show(jpeg(10, 10));
        assert_eq!(next(&mut updates).await, shown(&cached));

        let decoding = hold_decoding().await;
        let started = Instant::now();
        covers.show(jpeg(20, 20));
        assert_eq!(next(&mut updates).await, cleared());
        assert!(started.elapsed() >= OUTDATED);
        // Shown when it loads later.
        drop(decoding);
        let late = next(&mut updates).await;
        assert_eq!(late, shown(&store.load(jpeg(20, 20)).await.unwrap()));

        // A failure clears at once, and is logged.
        let started = Instant::now();
        covers.show(b"not an image".to_vec());
        assert_eq!(next(&mut updates).await, cleared());
        assert!(started.elapsed() < OUTDATED);
    }

    #[tokio::test(start_paused = true)]
    async fn clear_ends_a_load() {
        let (_store, _cached, covers, mut updates) = setup().await;
        let decoding = hold_decoding().await;
        covers.show(jpeg(20, 20));
        covers.clear();
        assert_eq!(next(&mut updates).await, cleared());
        drop(decoding);
        assert!(quiet(&mut updates).await);
        // Cleared again: nothing to send.
        covers.clear();
        assert!(quiet(&mut updates).await);
    }

    #[tokio::test(start_paused = true)]
    async fn dropping_it_ends_the_work() {
        let (_store, _cached, covers, mut updates) = setup().await;
        let decoding = hold_decoding().await;
        covers.show(jpeg(20, 20));
        drop(covers);
        drop(decoding);
        assert!(quiet(&mut updates).await);
    }

    #[tokio::test(start_paused = true)]
    async fn a_player_that_is_gone() {
        let (_store, _cached, covers, updates) = setup().await;
        // The driver stopped: updates fail, and the work for the player ends.
        drop(updates);
        covers.show(jpeg(10, 10));
        sleep(Duration::from_secs(5)).await;
        covers.show(jpeg(20, 20));
        covers.clear();
    }
}
