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
/// The largest number of items of a page; a Remote that asks for more gets this many.
const MAX_LIMIT: u32 = 100;
/// The most characters of the id, the texts, the class and the type of a media item.
const MAX_TEXT: usize = 255;
/// The most characters of the thumbnail of a media item.
const MAX_THUMBNAIL: usize = 32_768;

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
///                 // The id comes from the position in the whole list, so it does not depend
///                 // on the page.
///                 let all = self.albums.iter().enumerate();
///                 let page = all.skip(request.paging.offset()).take(request.paging.limit as usize);
///                 let albums = page.map(|(n, title)| {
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
///
/// A panic in a browser is caught: the Remote gets an error response. This needs unwinding: built with `panic = "abort"`, the driver ends instead.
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

impl Default for Paging {
    /// The first page of 10 items, what a Remote gets when it names no paging.
    fn default() -> Self {
        Self::new(DEFAULT_PAGE, DEFAULT_LIMIT)
    }
}

impl Paging {
    /// A page, starting with 1, of `limit` items, for example to test a [`MediaBrowser`].
    pub fn new(page: u32, limit: u32) -> Self {
        Self { page, limit }
    }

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
    /// ids that stay valid, or say with
    /// [`with_stable_ids`](crate::entity::Entity::<crate::entity::MediaPlayer>::with_stable_ids)
    /// that there are none.
    pub stable_ids: bool,
    /// The part of the children the Remote asks for.
    pub paging: Paging,
}

impl BrowseRequest {
    /// A request for the top level with the default paging, for example to test a
    /// [`MediaBrowser`]. The fields can be changed.
    pub fn new() -> Self {
        Self {
            media_id: None,
            media_type: None,
            stable_ids: false,
            paging: Paging::default(),
        }
    }
}

impl Default for BrowseRequest {
    fn default() -> Self {
        Self::new()
    }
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

impl SearchRequest {
    /// A request to search all media with the default paging, for example to test a
    /// [`MediaBrowser`]. The fields can be changed.
    pub fn new(query: impl Into<String>) -> Self {
        Self {
            query: query.into(),
            media_id: None,
            media_type: None,
            stable_ids: false,
            media_classes: Vec::new(),
            paging: Paging::default(),
        }
    }
}

/// A media item: something that can be played, or that contains other items.
///
/// ```
/// use ucr_integration::media::MediaItem;
///
/// let album = MediaItem::new("album-7", "Kind of Blue")
///     .artist("Miles Davis")
///     .media_class("album")
///     .media_type("album")
///     .thumbnail("http://host/covers/7.jpg")
///     .browsable()
///     .playable();
/// ```
///
/// An item is sent as the Integration API defines it; lengths count characters:
/// - The title must not be empty, and the id has at most 255 characters: an item without
///   them is not sent, with a warning.
/// - A title, subtitle, artist or album over 255 characters is cut to 255.
/// - A class or type over 255 characters, or a thumbnail over 32768, is not sent: cut, it
///   would name something else.
/// - An empty subtitle, artist, album, class, type or thumbnail counts as not set.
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

    /// Sets the type of the item: one of the content types of the Integration API, such as
    /// `album`, `music` or `tv_show`, or a type or URI of the device. It comes back with the id
    /// when the item is browsed or played.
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

    /// Sets an image of the item: a URL the Remote can fetch, an icon, or a base64 image, of
    /// at most 32768 characters. Prefer a URL: images in the message make a page of items very
    /// large.
    #[must_use]
    pub fn thumbnail(mut self, thumbnail: impl Into<String>) -> Self {
        self.thumbnail = Some(thumbnail.into());
        self
    }

    /// Sets the thumbnail to artwork of an [`ArtworkStore`](crate::artwork::ArtworkStore), such
    /// as [deferred](crate::artwork::ArtworkStore::defer) artwork. Each Remote gets it in the
    /// form it can show. Needs the feature `artwork`.
    #[cfg(feature = "artwork")]
    #[must_use]
    pub fn artwork(mut self, artwork: &crate::artwork::Artwork) -> Self {
        self.thumbnail = artwork.thumbnail();
        self
    }

    /// Sets the duration in seconds.
    #[must_use]
    pub fn duration(mut self, seconds: u32) -> Self {
        self.duration = Some(seconds);
        self
    }

    /// Sets the items the item contains: the page the request asked for. Only the browsed item
    /// has items: the items of a child and of search results are not sent, with a warning. An
    /// item that can be neither browsed, played nor searched has no use on the Remote.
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
    /// The paging with its defaults, at most 100 items a page. `None` if it asks for page 0 or
    /// for no items.
    fn checked(&self) -> Option<Paging> {
        let page = self.page.unwrap_or(DEFAULT_PAGE);
        let limit = self.limit.unwrap_or(DEFAULT_LIMIT).min(MAX_LIMIT);
        (page >= 1 && limit >= 1).then_some(Paging { page, limit })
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

/// The pagination of an answer: `limit` is the number of items it returns, as the API defines.
fn pagination(paging: Paging, returned: usize, total: Option<u32>) -> Value {
    let limit = u32::try_from(returned).unwrap_or(u32::MAX);
    let mut pagination = json!({ "page": paging.page, "limit": limit });
    if let Some(total) = total {
        pagination["count"] = total.into();
    }
    pagination
}

/// Puts an item in the shape the API defines for it. Returns `false` for an item that cannot
/// be sent: one without a title, or with an id that is too long.
fn conform(item: &mut MediaItem) -> bool {
    let media_id = &item.media_id;
    if item.title.is_empty() {
        warn!(%media_id, "a media item without a title is not sent");
        return false;
    }
    if item.media_id.chars().count() > MAX_TEXT {
        let media_id: String = item.media_id.chars().take(40).collect();
        warn!(%media_id, "a media item whose id is over {MAX_TEXT} characters is not sent");
        return false;
    }
    cut(media_id, "title", &mut item.title);
    for (name, text) in [
        ("subtitle", &mut item.subtitle),
        ("artist", &mut item.artist),
        ("album", &mut item.album),
    ] {
        if let Some(value) = text {
            cut(media_id, name, value);
        }
        if text.as_ref().is_some_and(String::is_empty) {
            *text = None;
        }
    }
    for (name, value, max) in [
        ("media_class", &mut item.media_class, MAX_TEXT),
        ("media_type", &mut item.media_type, MAX_TEXT),
        ("thumbnail", &mut item.thumbnail, MAX_THUMBNAIL),
    ] {
        let Some(text) = value else { continue };
        if text.chars().count() > max {
            warn!(%media_id, "the {name} of a media item is over {max} characters and not sent");
            *value = None;
        } else if text.is_empty() {
            *value = None;
        }
    }
    true
}

/// Cuts a text of a media item to the length the API allows.
fn cut(media_id: &str, name: &str, text: &mut String) {
    if let Some((end, _)) = text.char_indices().nth(MAX_TEXT) {
        warn!(%media_id, "the {name} of a media item is cut to {MAX_TEXT} characters");
        text.truncate(end);
    }
}

/// The items of an answer that can be sent, at most `limit` of them: the page the Remote asked
/// for.
fn conform_page(items: &mut Vec<MediaItem>, limit: u32) {
    items.retain_mut(conform);
    if items.len() > limit as usize {
        warn!(
            returned = items.len(),
            limit, "a media answer has more items than the page; the rest is not sent"
        );
        items.truncate(limit as usize);
    }
}

/// Takes away the items of an item that may not have any: the API allows one level of nesting.
fn drop_items(item: &mut MediaItem, what: &str) {
    if item.items.take().is_some() {
        warn!(media_id = %item.media_id, "the items of {what} are not sent");
    }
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
                    let mut result = browser.browse(request).await?;
                    // An answer without its item is no answer.
                    if !conform(&mut result.media) {
                        return Err(CommandError::Failed(
                            "the browsed media item cannot be sent".into(),
                        ));
                    }
                    if let Some(children) = &mut result.media.items {
                        conform_page(children, paging.limit);
                        for child in children {
                            drop_items(child, "a child of a browsed item");
                        }
                    }
                    let returned = result.media.items.as_ref().map_or(0, Vec::len);
                    let pagination = pagination(paging, returned, result.total);
                    let data = json!({ "media": result.media, "pagination": pagination });
                    Ok(MediaAnswer::Browse(data))
                }
                MediaQuery::Search(request) => {
                    let paging = request.paging;
                    let mut result = browser.search(request).await?;
                    conform_page(&mut result.items, paging.limit);
                    for item in &mut result.items {
                        drop_items(item, "a search result");
                    }
                    let pagination = pagination(paging, result.items.len(), result.total);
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
        let request: WireBrowse = data(Some(json!({ "entity_id": "mp-1" }))).unwrap();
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

        let request: WireBrowse = data(Some(json!({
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

        assert!(data::<WireBrowse>(Some(json!({ "media_id": "x" }))).is_none());
    }

    #[test]
    fn paging_is_checked() {
        let paging = |paging: Value| {
            let request: WireBrowse =
                data(Some(json!({ "entity_id": "mp-1", "paging": paging }))).unwrap();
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
        // More than 100 items a page are 100: the API sets no maximum.
        assert_eq!(paging(json!({ "limit": 500 })), Some(Paging::new(1, 100)));
        assert_eq!(paging(json!({ "limit": 0 })), None);
        assert_eq!(paging(json!({ "page": 0 })), None);
        assert_eq!(Paging { page: 1, limit: 10 }.offset(), 0);
    }

    #[test]
    fn requests_can_be_built_for_tests() {
        let mut browse = BrowseRequest::new();
        browse.media_id = Some("album-7".into());
        assert_eq!(browse.paging, Paging::new(1, 10));
        assert_eq!(SearchRequest::new("blue").query, "blue");
    }

    #[tokio::test]
    async fn only_one_level_of_items_is_sent() {
        struct Nested;
        impl MediaBrowser for Nested {
            async fn browse(&self, _: BrowseRequest) -> Result<BrowseResult, CommandError> {
                let grandchild = MediaItem::new("t", "Track").playable();
                let child = MediaItem::new("a", "Album")
                    .browsable()
                    .items([grandchild.clone()]);
                Ok(BrowseResult::new(
                    MediaItem::new("r", "Root").items([child]),
                ))
            }
            async fn search(&self, _: SearchRequest) -> Result<SearchResult, CommandError> {
                let item = MediaItem::new("a", "Album").playable();
                Ok(SearchResult::new([
                    item.items([MediaItem::new("t", "Track")])
                ]))
            }
        }
        let browser = erase(Arc::new(Nested));
        let Ok(MediaAnswer::Browse(browsed)) =
            browser(MediaQuery::Browse(BrowseRequest::new())).await
        else {
            panic!("no browse answer");
        };
        assert_eq!(browsed["media"]["items"][0]["media_id"], "a");
        assert!(browsed["media"]["items"][0].get("items").is_none());
        let query = MediaQuery::Search(SearchRequest::new("x"));
        let Ok(MediaAnswer::Search(found)) = browser(query).await else {
            panic!("no search answer");
        };
        assert!(found["media"][0].get("items").is_none());
    }

    #[test]
    fn an_item_is_sent_in_the_shape_of_the_api() {
        let long = "é".repeat(300);
        let mut item = MediaItem::new("id", long.clone())
            .subtitle(long.clone())
            .artist("")
            .album("Kind of Blue")
            .media_class("c".repeat(256))
            .media_type("")
            .thumbnail("t".repeat(32_769));
        assert!(conform(&mut item));
        // Cut by characters, not bytes.
        assert_eq!(item.title, "é".repeat(255));
        assert_eq!(item.subtitle.as_deref(), Some(&*"é".repeat(255)));
        assert_eq!(item.album.as_deref(), Some("Kind of Blue"));
        for value in [
            &item.artist,
            &item.media_class,
            &item.media_type,
            &item.thumbnail,
        ] {
            assert_eq!(*value, None);
        }

        // At the limits.
        let mut item = MediaItem::new("i".repeat(255), "x".repeat(255))
            .media_type("m".repeat(255))
            .thumbnail("t".repeat(32_768));
        let kept = item.clone();
        assert!(conform(&mut item));
        assert_eq!(item, kept);

        assert!(!conform(&mut MediaItem::new("id", "")));
        assert!(!conform(&mut MediaItem::new("i".repeat(256), "Title")));
        // An empty id is allowed, for an item that cannot be played.
        assert!(conform(&mut MediaItem::new("", "Library")));
    }

    #[tokio::test]
    async fn an_answer_has_only_items_that_can_be_sent_and_at_most_a_page() {
        struct Many;
        impl MediaBrowser for Many {
            async fn browse(&self, request: BrowseRequest) -> Result<BrowseResult, CommandError> {
                if request.media_id.as_deref() == Some("untitled") {
                    return Ok(BrowseResult::new(MediaItem::new("untitled", "")));
                }
                let mut items = vec![MediaItem::new("no title", "")];
                items.extend((0..20).map(|i| MediaItem::new(i.to_string(), "Track")));
                Ok(BrowseResult::new(MediaItem::new("r", "Root").items(items)))
            }
            async fn search(&self, _: SearchRequest) -> Result<SearchResult, CommandError> {
                let items = (0..200).map(|i| MediaItem::new(i.to_string(), "Track"));
                Ok(SearchResult::new(items))
            }
        }
        let browser = erase(Arc::new(Many));
        let mut request = BrowseRequest::new();
        request.paging = Paging::new(1, 5);
        let Ok(MediaAnswer::Browse(browsed)) = browser(MediaQuery::Browse(request)).await else {
            panic!("no browse answer");
        };
        let items = browsed["media"]["items"].as_array().unwrap();
        let ids: Vec<&str> = items
            .iter()
            .map(|i| i["media_id"].as_str().unwrap())
            .collect();
        assert_eq!(ids, ["0", "1", "2", "3", "4"]);
        assert_eq!(browsed["pagination"]["limit"], 5);

        let Ok(MediaAnswer::Search(found)) =
            browser(MediaQuery::Search(SearchRequest::new("x"))).await
        else {
            panic!("no search answer");
        };
        assert_eq!(found["media"].as_array().unwrap().len(), 10);

        // The browsed item itself cannot be sent: the request fails.
        let mut request = BrowseRequest::new();
        request.media_id = Some("untitled".into());
        let answer = browser(MediaQuery::Browse(request)).await;
        assert!(matches!(answer, Err(CommandError::Failed(_))), "{answer:?}");
    }

    #[test]
    fn search_requests() {
        let request: WireSearch = data(Some(json!({
            "entity_id": "mp-1", "query": "miles",
            "filter": { "media_classes": ["album", "track"] }
        })))
        .unwrap();
        let request = request.into_request().unwrap();
        assert_eq!(request.query, "miles");
        assert_eq!(request.media_classes, ["album", "track"]);
        assert_eq!(request.paging, Paging { page: 1, limit: 10 });

        let request: WireSearch =
            data(Some(json!({ "entity_id": "mp-1", "query": "miles" }))).unwrap();
        assert!(request.into_request().unwrap().media_classes.is_empty());
        assert!(data::<WireSearch>(Some(json!({ "entity_id": "mp-1" }))).is_none());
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
                // `limit` is the number of items the answer returns: none.
                "pagination": { "page": 2, "limit": 0, "count": 42 }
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
