//! The artwork of one media player, which follows the latest source.

use std::time::Duration;

use futures_util::FutureExt;
use futures_util::future::BoxFuture;
use tokio::sync::watch;
use tokio::time::{Instant, sleep_until};
use tracing::warn;

use super::{Artwork, ArtworkError, ArtworkSource, ArtworkStore};
use crate::entity::{EntityHandle, MediaPlayer, MediaPlayerUpdate};

/// How long the previous image stays while a new one loads.
const OUTDATED: Duration = Duration::from_secs(1);

/// The artwork of one media player: the latest source wins. Get it from
/// [`ArtworkStore::for_player`].
///
/// [`show`](Self::show) returns at once and reports the artwork for the player once it is
/// loaded, unless another source was shown or the artwork was cleared meanwhile: a slow image of
/// the previous track never replaces the one of the current track. If the new image is not
/// loaded within a second, or fails, the previous one is cleared, also while the user skips
/// through several tracks; a failure is logged as a warning. Dropping it ends the work for the player.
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

    /// Shows the artwork of a source for the player, once it is loaded. It can be called with
    /// every event of the device: a source that is shown or being loaded is not loaded again,
    /// and the Remote gets nothing new unless the image was cleared meanwhile, for example with
    /// [`clear_media`](MediaPlayerUpdate::clear_media). A source that failed is tried again
    /// after a minute. No I/O.
    pub fn show(&self, source: impl Into<ArtworkSource>) {
        let source = source.into();
        let name = self.store_name(&source);
        self.wanted.send_replace(Wanted::Show { name, source });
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

/// A load that runs for a player.
struct Loading<'a> {
    name: String,
    /// The source, for the log.
    source: Option<String>,
    result: BoxFuture<'a, Result<Artwork, ArtworkError>>,
}

/// Reports the artwork that is wanted for the player, until the [`PlayerArtwork`] is dropped
/// or the driver stops.
async fn follow(
    store: ArtworkStore,
    player: EntityHandle<MediaPlayer>,
    mut wanted: watch::Receiver<Wanted>,
) {
    let clear = || player.update(MediaPlayerUpdate::new().clear_images());
    let report = |artwork: &Artwork| player.update(MediaPlayerUpdate::new().artwork(artwork));
    // The artwork that was reported last, with the name of its source.
    let mut shown: Option<(String, Artwork)> = None;
    let mut load: Option<Loading<'_>> = None;
    // When the previous image is cleared: a second after the first source that replaces it.
    let mut outdated: Option<Instant> = None;
    // The source that failed last, to log it once.
    let mut failed: Option<String> = None;
    loop {
        let updated = tokio::select! {
            changed = wanted.changed() => {
                if changed.is_err() {
                    return;
                }
                let current = wanted.borrow_and_update().clone();
                match current {
                    Wanted::Nothing => Ok(()),
                    Wanted::Clear => {
                        (shown, load, outdated) = (None, None, None);
                        clear().await
                    }
                    Wanted::Show { name, .. } if load.as_ref().is_some_and(|l| l.name == name) => {
                        Ok(())
                    }
                    Wanted::Show { name, source } => {
                        load = None;
                        let same = shown.as_ref().filter(|(n, _)| *n == name);
                        if let Some((_, artwork)) = same
                            && store.inner.holds(artwork).await
                        {
                            // The driver may have cleared the image. If not, the engine sends
                            // nothing.
                            outdated = None;
                            report(artwork).await
                        } else {
                            outdated.get_or_insert(Instant::now() + OUTDATED);
                            load = Some(Loading {
                                name,
                                source: source.items.first().map(|item| item.describe()),
                                result: store.load(source).boxed(),
                            });
                            Ok(())
                        }
                    }
                }
            }
            loaded = async {
                match &mut load {
                    Some(load) => (&mut load.result).await,
                    None => std::future::pending().await,
                }
            } => {
                outdated = None;
                let Some(Loading { name, source, .. }) = load.take() else {
                    continue;
                };
                match loaded {
                    Ok(artwork) => {
                        failed = None;
                        let reported = report(&artwork).await;
                        shown = Some((name, artwork));
                        reported
                    }
                    Err(error) => {
                        // A driver may show the same source with each event of its device.
                        if failed.as_ref() != Some(&name) {
                            warn!(source, %error, "the artwork of a media player cannot be loaded");
                        }
                        (shown, failed) = (None, Some(name));
                        clear().await
                    }
                }
            }
            () = async {
                match outdated {
                    Some(at) => sleep_until(at).await,
                    None => std::future::pending().await,
                }
            } => {
                (shown, outdated) = (None, None);
                clear().await
            }
        };
        if updated.is_err() {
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
        // The same source again: the same value, of which a Remote gets nothing. It comes back
        // if the driver cleared the media.
        covers.show(jpeg(10, 10));
        assert_eq!(next(&mut updates).await, shown(&cached));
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
    async fn an_outdated_image_is_cleared_while_the_user_skips() {
        let (_store, cached, covers, mut updates) = setup().await;
        covers.show(jpeg(10, 10));
        assert_eq!(next(&mut updates).await, shown(&cached));

        // Each new source comes before the one before was loading for a second.
        let _decoding = hold_decoding().await;
        let started = Instant::now();
        for n in 0..4 {
            covers.show(jpeg(20 + n, 20));
            sleep(Duration::from_millis(400)).await;
        }
        assert_eq!(updates.next(), Some(cleared()));
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[tokio::test(start_paused = true)]
    async fn the_same_source_while_it_loads_does_not_start_again() {
        let (store, _cached, covers, mut updates) = setup().await;
        let decoding = hold_decoding().await;
        covers.show(jpeg(20, 20));
        sleep(Duration::from_millis(600)).await;
        covers.show(jpeg(20, 20));
        sleep(Duration::from_millis(600)).await;
        // The second runs from the first call.
        assert_eq!(updates.next(), Some(cleared()));
        drop(decoding);
        let loaded = next(&mut updates).await;
        assert_eq!(loaded, shown(&store.load(jpeg(20, 20)).await.unwrap()));
    }

    #[cfg(feature = "artwork-download")]
    #[tokio::test]
    async fn a_source_that_failed_is_tried_again() {
        use std::sync::atomic::{AtomicBool, Ordering};

        use crate::artwork::download::tests::{Reply, Server, provider};

        provider();
        let online = std::sync::Arc::new(AtomicBool::new(false));
        let server = Server::start({
            let online = online.clone();
            move |_| match online.load(Ordering::SeqCst) {
                true => Reply::Image(jpeg(30, 30)),
                false => Reply::Status(500),
            }
        })
        .await;
        let (_store, _cached, covers, mut updates) = setup().await;
        let url = format!("{}/logo.jpg", server.url);
        covers.show(url.as_str());
        assert_eq!(next(&mut updates).await, cleared());

        online.store(true, Ordering::SeqCst);
        tokio::time::pause();
        tokio::time::advance(Duration::from_secs(61)).await;
        tokio::time::resume();
        covers.show(url.as_str());
        let update = next(&mut updates).await;
        assert!(update["media_image_url"].is_string(), "{update:?}");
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
