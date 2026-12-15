//! A media player whose library a Remote can browse and search. The library is a few albums
//! with their tracks; "playing" a track sets the title, the duration and the position.
//!
//! Run it with `cargo run --example media_browse` and register it in the Remote as an
//! external integration with the URL `ws://<address of this computer>:9098`.

use tracing::info;
use ucr_integration::entity::{
    CommandError, CommandHandler, EntityHandle, MediaPlayer, MediaPlayerCommand,
    MediaPlayerFeature, MediaPlayerState, MediaPlayerUpdate,
};
use ucr_integration::media::{
    BrowseRequest, BrowseResult, MediaBrowser, MediaItem, SearchRequest, SearchResult,
};
use ucr_integration::setup::{Field, Form};
use ucr_integration::{DriverMetadata, Error, Integration};

/// The albums of the library, each with its artist and its tracks.
const ALBUMS: [(&str, &str, &[&str]); 3] = [
    (
        "Kind of Blue",
        "Miles Davis",
        &["So What", "Freddie Freeloader", "Blue in Green"],
    ),
    (
        "Blue Train",
        "John Coltrane",
        &["Blue Train", "Moment's Notice", "Locomotion"],
    ),
    ("Moanin'", "Art Blakey", &["Moanin'", "Are You Real"]),
];
/// Every track of the example is this long, in seconds.
const TRACK_LENGTH: u32 = 300;

/// The item of an album, without its tracks. Its id is `album/<number>`.
fn album(number: usize) -> MediaItem {
    let (title, artist, _) = ALBUMS[number];
    MediaItem::new(format!("album/{number}"), title)
        .artist(artist)
        .media_class("album")
        .browsable()
}

/// The item of a track. Its id is `track/<album>/<number>`.
fn track(album: usize, number: usize) -> MediaItem {
    let (album_title, artist, tracks) = ALBUMS[album];
    MediaItem::new(format!("track/{album}/{number}"), tracks[number])
        .artist(artist)
        .album(album_title)
        .media_class("track")
        .duration(TRACK_LENGTH)
        .playable()
}

/// The album and the track of an id like `track/1/2`, if there is such a track.
fn track_of(media_id: &str) -> Option<(usize, usize)> {
    let (album, number) = media_id.strip_prefix("track/")?.split_once('/')?;
    let (album, number) = (album.parse().ok()?, number.parse().ok()?);
    let (_, _, tracks) = ALBUMS.get::<usize>(album)?;
    (number < tracks.len()).then_some((album, number))
}

/// The player: it executes the commands and answers what a Remote browses and searches.
struct Player;

impl CommandHandler<MediaPlayer> for Player {
    async fn command(
        &self,
        player: &EntityHandle<MediaPlayer>,
        command: MediaPlayerCommand,
    ) -> Result<(), CommandError> {
        let update = match command {
            MediaPlayerCommand::PlayMedia { media_id, .. } => {
                let unknown = || CommandError::NotFound(format!("no track {media_id}"));
                let (album, number) = track_of(&media_id).ok_or_else(unknown)?;
                let (album_title, artist, tracks) = ALBUMS[album];
                info!("playing {}", tracks[number]);
                // A new item: a new position, which the Remote counts on from while playing.
                MediaPlayerUpdate::new()
                    .state(MediaPlayerState::Playing)
                    .title(tracks[number])
                    .artist(artist)
                    .album(album_title)
                    .duration(TRACK_LENGTH)
                    .position(0)
            }
            MediaPlayerCommand::PlayPause => MediaPlayerState::Paused.into(),
            MediaPlayerCommand::Stop => MediaPlayerState::On.into(),
            _ => return Err(CommandError::NotImplemented("not in this example".into())),
        };
        player.update(update).await.ok();
        Ok(())
    }
}

impl MediaBrowser for Player {
    async fn browse(&self, request: BrowseRequest) -> Result<BrowseResult, CommandError> {
        // The Remote asks for a page of the items: skip what is before it, take its size.
        let (offset, limit) = (request.paging.offset(), request.paging.limit as usize);
        match request.media_id.as_deref() {
            // The root: the albums.
            None => {
                let albums = (0..ALBUMS.len()).skip(offset).take(limit).map(album);
                let root = MediaItem::new("root", "Albums")
                    .media_class("directory")
                    .items(albums);
                Ok(BrowseResult::new(root).total(ALBUMS.len() as u32))
            }
            // An album: its tracks.
            Some(id) => {
                let number = id.strip_prefix("album/").and_then(|n| n.parse().ok());
                let number: usize = number
                    .filter(|number| *number < ALBUMS.len())
                    .ok_or_else(|| CommandError::NotFound(format!("no album {id}")))?;
                let tracks = ALBUMS[number].2;
                let page = (0..tracks.len()).skip(offset).take(limit);
                let items = page.map(|track_number| track(number, track_number));
                Ok(BrowseResult::new(album(number).items(items)).total(tracks.len() as u32))
            }
        }
    }

    async fn search(&self, request: SearchRequest) -> Result<SearchResult, CommandError> {
        let query = request.query.to_lowercase();
        let matches = |text: &str| text.to_lowercase().contains(&query);
        let mut found = Vec::new();
        for (number, (title, artist, tracks)) in ALBUMS.iter().enumerate() {
            if matches(title) || matches(artist) {
                found.push(album(number));
            }
            let tracks = tracks.iter().enumerate();
            found.extend(
                tracks
                    .filter(|(_, title)| matches(title))
                    .map(|(track_number, _)| track(number, track_number)),
            );
        }
        let total = found.len() as u32;
        let (offset, limit) = (request.paging.offset(), request.paging.limit as usize);
        Ok(SearchResult::new(found.into_iter().skip(offset).take(limit)).total(total))
    }
}

#[tokio::main]
async fn main() -> Result<(), Error> {
    // The level is info, or what the environment variable `UC_LOG_LEVEL` says.
    ucr_integration::logging::init();

    let metadata = DriverMetadata::new(
        "media-browse-example",
        "Media browsing example",
        env!("CARGO_PKG_VERSION"),
    )?
    // Its own port, so that several examples can run and be configured at once.
    .with_port(9098)
    // The first page of the setup: the Remote keeps it until the version changes, so it
    // only says what the example does.
    .with_setup_form(Form::new("Media browsing example").field(Field::label(
        "info",
        "About this example",
        "A media player whose library can be browsed and searched: a few albums with their tracks.",
    )));
    let integration = Integration::builder(metadata).bind().await?;
    info!("listening on {}", integration.local_addr());

    let player = MediaPlayer::entity("media_player.library", "Record shelf")
        .with_features([
            MediaPlayerFeature::PlayPause,
            MediaPlayerFeature::Stop,
            MediaPlayerFeature::MediaTitle,
            MediaPlayerFeature::MediaArtist,
            MediaPlayerFeature::MediaAlbum,
            MediaPlayerFeature::MediaDuration,
            MediaPlayerFeature::MediaPosition,
            MediaPlayerFeature::PlayMedia,
            MediaPlayerFeature::BrowseMedia,
            MediaPlayerFeature::SearchMedia,
        ])
        .with_attributes(MediaPlayerState::On);
    integration
        .handle()
        .add_media_player(player, Player)
        .await?;

    // Until Ctrl-C or SIGTERM.
    integration.run_until_shutdown().await
}
