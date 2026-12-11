//! Browsing and searching the media of a media player.
//!
//! A driver implements [`MediaBrowser`] for a media player and adds the player with
//! [`IntegrationHandle::add_media_player`](crate::IntegrationHandle::add_media_player). The
//! Remote then shows the media of the device, and plays an item with the command
//! [`MediaPlayerCommand::PlayMedia`](crate::entity::MediaPlayerCommand::PlayMedia).

use std::future::Future;
use std::panic::AssertUnwindSafe;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use futures_util::FutureExt;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::mpsc;
use tracing::{error, warn};

use crate::engine::Command;
use crate::engine::core::{ConnId, Input};
use crate::entity::CommandError;

/// The page of a request that names none.
const DEFAULT_PAGE: u32 = 1;
/// The number of items of a page of a request that names none.
const DEFAULT_LIMIT: u32 = 10;
/// The largest number of items a Remote may ask for.
const MAX_LIMIT: u32 = 100;

/// Answers the requests of a Remote to browse and search the media of a media player.
///
/// The library calls the functions on a task of their own, several at a time if a Remote sends
/// several requests. A call that takes longer than the command timeout (10 seconds unless
/// [configured](crate::IntegrationBuilder::command_timeout)) is dropped and answered as timed
/// out.
///
/// ```
/// use ucr_integration::entity::CommandError;
/// use ucr_integration::media::{BrowseRequest, BrowseResult, MediaBrowser, MediaItem};
///
/// struct Library { albums: Vec<String> }
///
/// impl MediaBrowser for Library {
///     async fn browse(&self, request: BrowseRequest) -> Result<BrowseResult, CommandError> {
///         match request.media_id.as_deref() {
///             // The top level: the albums of the requested page.
///             None => {
///                 let page = self.albums.iter().skip(request.paging.offset());
///                 let albums = page.take(request.paging.limit as usize).enumerate().map(|(n, title)| {
///                     MediaItem::new(format!("album-{n}"), title).media_class("album").playable()
///                 });
///                 let root = MediaItem::new("root", "Albums").media_class("directory").items(albums);
///                 Ok(BrowseResult::new(root).total(self.albums.len() as u32))
///             }
///             Some(id) => Err(CommandError::NotFound(format!("no media with the id {id}"))),
///         }
///     }
/// }
/// ```
pub trait MediaBrowser: Send + Sync + 'static {
    /// Returns a media item with its children: the top level of the media if the request names
    /// no item, the named item otherwise.
    fn browse(
        &self,
        request: BrowseRequest,
    ) -> impl Future<Output = Result<BrowseResult, CommandError>> + Send;

    /// Returns the media items that match a query. The default says that searching is not
    /// implemented.
    fn search(
        &self,
        request: SearchRequest,
    ) -> impl Future<Output = Result<SearchResult, CommandError>> + Send {
        let _ = request;
        async { Err(CommandError::NotImplemented("media search".into())) }
    }
}

/// Which part of a list a Remote asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct Paging {
    /// The page, starting with 1.
    pub page: u32,
    /// The number of items of a page, from 1 to 100.
    pub limit: u32,
}

impl Paging {
    /// The number of items before the page.
    pub fn offset(&self) -> usize {
        (self.page.saturating_sub(1) as usize).saturating_mul(self.limit as usize)
    }
}

/// A request to browse media.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct BrowseRequest {
    /// The id of the item to browse; `None` for the top level.
    pub media_id: Option<String>,
    /// The type of the item to browse.
    pub media_type: Option<String>,
    /// Whether the Remote will store the ids of the result, for example in a shortcut. Return
    /// ids that stay valid, or say with the feature options of the entity that there are none.
    pub stable_ids: bool,
    /// The part of the children the Remote asks for.
    pub paging: Paging,
}

/// A request to search media.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct SearchRequest {
    /// What the user typed.
    pub query: String,
    /// The id of the item to search in; `None` for all media.
    pub media_id: Option<String>,
    /// The type of the item to search in.
    pub media_type: Option<String>,
    /// Whether the Remote will store the ids of the result.
    pub stable_ids: bool,
    /// The media classes to search for, such as `album` or `track`; empty for all.
    pub media_classes: Vec<String>,
    /// The part of the result the Remote asks for.
    pub paging: Paging,
}

/// A media item: something that can be played, or that contains other items.
///
/// ```
/// use ucr_integration::media::MediaItem;
///
/// let album = MediaItem::new("album-7", "Kind of Blue")
///     .artist("Miles Davis")
///     .media_class("album")
///     .media_type("ALBUM")
///     .thumbnail("http://host/covers/7.jpg")
///     .browsable()
///     .playable();
/// ```
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MediaItem {
    media_id: String,
    title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    subtitle: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    artist: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    album: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    media_class: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    media_type: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    can_browse: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    can_play: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    can_search: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    thumbnail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    duration: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    items: Option<Vec<MediaItem>>,
}

impl MediaItem {
    /// An item with the id the device knows it by, and a title.
    pub fn new(media_id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            media_id: media_id.into(),
            title: title.into(),
            subtitle: None,
            artist: None,
            album: None,
            media_class: None,
            media_type: None,
            can_browse: false,
            can_play: false,
            can_search: false,
            thumbnail: None,
            duration: None,
            items: None,
        }
    }

    /// Sets a second line below the title.
    #[must_use]
    pub fn subtitle(mut self, subtitle: impl Into<String>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    /// Sets the artist.
    #[must_use]
    pub fn artist(mut self, artist: impl Into<String>) -> Self {
        self.artist = Some(artist.into());
        self
    }

    /// Sets the album.
    #[must_use]
    pub fn album(mut self, album: impl Into<String>) -> Self {
        self.album = Some(album.into());
        self
    }

    /// Sets what the item is, by which the Remote chooses how to show it: one of `album`,
    /// `app`, `artist`, `channel`, `composer`, `directory`, `episode`, `game`, `genre`,
    /// `image`, `movie`, `music`, `playlist`, `podcast`, `radio`, `season`, `track`, `tv_show`,
    /// `url`, `video`, or a class of the driver.
    #[must_use]
    pub fn media_class(mut self, class: impl Into<String>) -> Self {
        self.media_class = Some(class.into());
        self
    }

    /// Sets the type of the item as the device knows it. It comes back with the id when the
    /// item is browsed or played.
    #[must_use]
    pub fn media_type(mut self, media_type: impl Into<String>) -> Self {
        self.media_type = Some(media_type.into());
        self
    }

    /// Says that the item contains other items and can be browsed.
    #[must_use]
    pub fn browsable(mut self) -> Self {
        self.can_browse = true;
        self
    }

    /// Says that the item can be played with the play media command.
    #[must_use]
    pub fn playable(mut self) -> Self {
        self.can_play = true;
        self
    }

    /// Says that a search can be limited to the item.
    #[must_use]
    pub fn searchable(mut self) -> Self {
        self.can_search = true;
        self
    }

    /// Sets an image of the item: a URL the Remote can fetch, an icon, or a base64 image.
    /// Prefer a URL: images in the message make a page of items very large.
    #[must_use]
    pub fn thumbnail(mut self, thumbnail: impl Into<String>) -> Self {
        self.thumbnail = Some(thumbnail.into());
        self
    }

    /// Sets the duration in seconds.
    #[must_use]
    pub fn duration(mut self, seconds: u32) -> Self {
        self.duration = Some(seconds);
        self
    }

    /// Sets the items the item contains: the page the request asked for.
    #[must_use]
    pub fn items(mut self, items: impl IntoIterator<Item = MediaItem>) -> Self {
        self.items = Some(items.into_iter().collect());
        self
    }
}

/// The answer to a [`BrowseRequest`]: the browsed item with the requested page of its children.
#[derive(Debug, Clone, PartialEq)]
pub struct BrowseResult {
    media: MediaItem,
    total: Option<u32>,
}

impl BrowseResult {
    /// The browsed item.
    pub fn new(media: MediaItem) -> Self {
        Self { media, total: None }
    }

    /// Sets how many children the item has in all, so that the Remote knows whether there are
    /// more pages.
    #[must_use]
    pub fn total(mut self, total: u32) -> Self {
        self.total = Some(total);
        self
    }
}

/// The answer to a [`SearchRequest`]: the requested page of the items that match.
#[derive(Debug, Clone, PartialEq)]
pub struct SearchResult {
    items: Vec<MediaItem>,
    total: Option<u32>,
}

impl SearchResult {
    /// The items that match.
    pub fn new(items: impl IntoIterator<Item = MediaItem>) -> Self {
        Self {
            items: items.into_iter().collect(),
            total: None,
        }
    }

    /// Sets how many items match in all.
    #[must_use]
    pub fn total(mut self, total: u32) -> Self {
        self.total = Some(total);
        self
    }
}

// ---- the wire ------------------------------------------------------------------------------

/// The paging of a request as a Remote sends it.
#[derive(Debug, Default, Deserialize)]
struct WirePaging {
    page: Option<u32>,
    limit: Option<u32>,
}

impl WirePaging {
    /// The paging with its defaults. `None` if it asks for page 0 or for too many items.
    fn checked(&self) -> Option<Paging> {
        let page = self.page.unwrap_or(DEFAULT_PAGE);
        let limit = self.limit.unwrap_or(DEFAULT_LIMIT);
        (page >= 1 && (1..=MAX_LIMIT).contains(&limit)).then_some(Paging { page, limit })
    }
}

/// The data of `browse_media`.
#[derive(Debug, Deserialize)]
pub(crate) struct WireBrowse {
    pub(crate) entity_id: String,
    #[serde(default)]
    media_id: Option<String>,
    #[serde(default)]
    media_type: Option<String>,
    #[serde(default)]
    stable_ids: Option<bool>,
    #[serde(default)]
    paging: Option<WirePaging>,
}

/// The data of `search_media`.
#[derive(Debug, Deserialize)]
pub(crate) struct WireSearch {
    pub(crate) entity_id: String,
    query: String,
    #[serde(default)]
    media_id: Option<String>,
    #[serde(default)]
    media_type: Option<String>,
    #[serde(default)]
    stable_ids: Option<bool>,
    #[serde(default)]
    filter: Option<WireFilter>,
    #[serde(default)]
    paging: Option<WirePaging>,
}

#[derive(Debug, Default, Deserialize)]
struct WireFilter {
    #[serde(default)]
    media_classes: Option<Vec<String>>,
}

impl WireBrowse {
    /// The request for the browser. `None` if the paging is invalid.
    pub(crate) fn into_request(self) -> Option<BrowseRequest> {
        Some(BrowseRequest {
            media_id: self.media_id,
            media_type: self.media_type,
            stable_ids: self.stable_ids.unwrap_or(false),
            paging: self.paging.unwrap_or_default().checked()?,
        })
    }
}

impl WireSearch {
    /// The request for the browser. `None` if the paging is invalid.
    pub(crate) fn into_request(self) -> Option<SearchRequest> {
        Some(SearchRequest {
            query: self.query,
            media_id: self.media_id,
            media_type: self.media_type,
            stable_ids: self.stable_ids.unwrap_or(false),
            media_classes: self
                .filter
                .unwrap_or_default()
                .media_classes
                .unwrap_or_default(),
            paging: self.paging.unwrap_or_default().checked()?,
        })
    }
}

/// A request for a media browser.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum MediaQuery {
    Browse(BrowseRequest),
    Search(SearchRequest),
}

/// The answer of a media browser, as the data of the response.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum MediaAnswer {
    /// For `media_browse`.
    Browse(Value),
    /// For `media_search`.
    Search(Value),
}

fn pagination(paging: Paging, total: Option<u32>) -> Value {
    let mut pagination = json!({ "page": paging.page, "limit": paging.limit });
    if let Some(total) = total {
        pagination["count"] = total.into();
    }
    pagination
}

type BrowserCall = Pin<Box<dyn Future<Output = Result<MediaAnswer, CommandError>> + Send>>;
/// A [`MediaBrowser`] of any type.
pub(crate) type ErasedBrowser = Arc<dyn Fn(MediaQuery) -> BrowserCall + Send + Sync>;

pub(crate) fn erase(browser: Arc<impl MediaBrowser>) -> ErasedBrowser {
    Arc::new(move |query| {
        let browser = browser.clone();
        Box::pin(async move {
            match query {
                MediaQuery::Browse(request) => {
                    let paging = request.paging;
                    let result = browser.browse(request).await?;
                    let pagination = pagination(paging, result.total);
                    let data = json!({ "media": result.media, "pagination": pagination });
                    Ok(MediaAnswer::Browse(data))
                }
                MediaQuery::Search(request) => {
                    let paging = request.paging;
                    let result = browser.search(request).await?;
                    let pagination = pagination(paging, result.total);
                    let data = json!({ "media": result.items, "pagination": pagination });
                    Ok(MediaAnswer::Search(data))
                }
            }
        })
    })
}

/// Starts the task that runs a browser for a request and reports the answer to the engine.
pub(crate) fn spawn(
    browser: &ErasedBrowser,
    query: MediaQuery,
    conn: ConnId,
    req_id: u32,
    deadline: Duration,
    engine: mpsc::Sender<Command>,
) {
    let call = browser(query);
    tokio::spawn(async move {
        // The browser is driver code: neither a panic nor a hang may go unanswered. Unwind
        // safety: nothing of the call is used after a panic.
        let call = AssertUnwindSafe(call).catch_unwind();
        let result = match tokio::time::timeout(deadline, call).await {
            Ok(Ok(result)) => result,
            Ok(Err(_)) => {
                error!("the media browser panicked");
                Err(CommandError::Failed(
                    "the media browser failed unexpectedly".into(),
                ))
            }
            Err(_) => {
                warn!("the media browser did not finish in time");
                Err(CommandError::Timeout)
            }
        };
        let finished = Input::MediaFinished {
            conn,
            req_id,
            result,
        };
        // An error means the engine has stopped.
        let _ = engine.send(Command::Input(finished)).await;
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::entity::data;

    #[test]
    fn browse_requests_have_defaults() {
        let request: WireBrowse = data(Some(&json!({ "entity_id": "mp-1" }))).unwrap();
        assert_eq!(request.entity_id, "mp-1");
        assert_eq!(
            request.into_request(),
            Some(BrowseRequest {
                media_id: None,
                media_type: None,
                stable_ids: false,
                paging: Paging { page: 1, limit: 10 },
            })
        );

        let request: WireBrowse = data(Some(&json!({
            "entity_id": "mp-1", "media_id": "album-7", "media_type": "ALBUM",
            "stable_ids": true, "paging": { "page": 3, "limit": 25 }
        })))
        .unwrap();
        let request = request.into_request().unwrap();
        assert_eq!(request.media_id.as_deref(), Some("album-7"));
        assert_eq!(request.media_type.as_deref(), Some("ALBUM"));
        assert!(request.stable_ids);
        assert_eq!(request.paging, Paging { page: 3, limit: 25 });
        assert_eq!(request.paging.offset(), 50);

        assert!(data::<WireBrowse>(Some(&json!({ "media_id": "x" }))).is_none());
    }

    #[test]
    fn paging_is_checked() {
        let paging = |paging: Value| {
            let request: WireBrowse =
                data(Some(&json!({ "entity_id": "mp-1", "paging": paging }))).unwrap();
            request.into_request().map(|request| request.paging)
        };
        assert_eq!(
            paging(json!({ "limit": 100 })),
            Some(Paging {
                page: 1,
                limit: 100
            })
        );
        assert_eq!(
            paging(json!({ "page": 2 })),
            Some(Paging { page: 2, limit: 10 })
        );
        assert_eq!(paging(json!({ "limit": 101 })), None);
        assert_eq!(paging(json!({ "limit": 0 })), None);
        assert_eq!(paging(json!({ "page": 0 })), None);
        assert_eq!(Paging { page: 1, limit: 10 }.offset(), 0);
    }

    #[test]
    fn search_requests() {
        let request: WireSearch = data(Some(&json!({
            "entity_id": "mp-1", "query": "miles",
            "filter": { "media_classes": ["album", "track"] }
        })))
        .unwrap();
        let request = request.into_request().unwrap();
        assert_eq!(request.query, "miles");
        assert_eq!(request.media_classes, ["album", "track"]);
        assert_eq!(request.paging, Paging { page: 1, limit: 10 });

        let request: WireSearch =
            data(Some(&json!({ "entity_id": "mp-1", "query": "miles" }))).unwrap();
        assert!(request.into_request().unwrap().media_classes.is_empty());
        assert!(data::<WireSearch>(Some(&json!({ "entity_id": "mp-1" }))).is_none());
    }

    #[test]
    fn an_item_is_sent_with_what_was_set() {
        assert_eq!(
            serde_json::to_value(MediaItem::new("id-1", "Title")).unwrap(),
            json!({ "media_id": "id-1", "title": "Title" })
        );
        let item = MediaItem::new("album-7", "Kind of Blue")
            .subtitle("1959")
            .artist("Miles Davis")
            .album("Kind of Blue")
            .media_class("album")
            .media_type("ALBUM")
            .browsable()
            .playable()
            .searchable()
            .thumbnail("http://host/7.jpg")
            .duration(2700)
            .items([MediaItem::new("track-1", "So What").playable()]);
        assert_eq!(
            serde_json::to_value(item).unwrap(),
            json!({
                "media_id": "album-7", "title": "Kind of Blue", "subtitle": "1959",
                "artist": "Miles Davis", "album": "Kind of Blue",
                "media_class": "album", "media_type": "ALBUM",
                "can_browse": true, "can_play": true, "can_search": true,
                "thumbnail": "http://host/7.jpg", "duration": 2700,
                "items": [{ "media_id": "track-1", "title": "So What", "can_play": true }]
            })
        );
    }

    struct Library;

    impl MediaBrowser for Library {
        async fn browse(&self, request: BrowseRequest) -> Result<BrowseResult, CommandError> {
            match request.media_id.as_deref() {
                None => Ok(BrowseResult::new(MediaItem::new("root", "Library")).total(42)),
                Some("panic") => panic!("the browser panics"),
                Some("slow") => std::future::pending().await,
                Some(id) => Err(CommandError::NotFound(format!("no media {id}"))),
            }
        }
    }

    async fn answer(query: MediaQuery) -> Result<MediaAnswer, CommandError> {
        let (engine, mut inputs) = mpsc::channel(1);
        let browser = erase(Arc::new(Library));
        spawn(&browser, query, 4, 9, Duration::from_millis(50), engine);
        match inputs.recv().await {
            Some(Command::Input(Input::MediaFinished {
                conn: 4,
                req_id: 9,
                result,
            })) => result,
            _ => panic!("the task reports the answer"),
        }
    }

    fn browse(media_id: Option<&str>) -> MediaQuery {
        MediaQuery::Browse(BrowseRequest {
            media_id: media_id.map(str::to_owned),
            media_type: None,
            stable_ids: false,
            paging: Paging { page: 2, limit: 5 },
        })
    }

    #[tokio::test]
    async fn the_answer_has_the_item_and_the_pagination() {
        assert_eq!(
            answer(browse(None)).await,
            Ok(MediaAnswer::Browse(json!({
                "media": { "media_id": "root", "title": "Library" },
                "pagination": { "page": 2, "limit": 5, "count": 42 }
            })))
        );
    }

    #[tokio::test]
    async fn failures_of_the_browser_are_answers_too() {
        assert_eq!(
            answer(browse(Some("x"))).await,
            Err(CommandError::NotFound("no media x".into()))
        );
        assert!(matches!(
            answer(browse(Some("panic"))).await,
            Err(CommandError::Failed(_))
        ));
        assert_eq!(
            answer(browse(Some("slow"))).await,
            Err(CommandError::Timeout)
        );

        // Searching is not implemented unless the browser does it.
        let search = MediaQuery::Search(SearchRequest {
            query: "miles".into(),
            media_id: None,
            media_type: None,
            stable_ids: false,
            media_classes: Vec::new(),
            paging: Paging { page: 1, limit: 10 },
        });
        assert!(matches!(
            answer(search).await,
            Err(CommandError::NotImplemented(_))
        ));
    }
}
