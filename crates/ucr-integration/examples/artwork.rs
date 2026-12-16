//! A media player with covers: the "Acme Jukebox" sends the bytes of the cover of each track,
//! and its library has a thumbnail for every album, loaded only when a Remote shows it. Next
//! and previous switch the track.
//!
//! The jukebox is imaginary, so this example draws its covers. Set `ACME_COVER_URL` to the URL
//! of an image to load the cover of the first album from there instead.
//!
//! Run it with `cargo run --example artwork --features artwork-download` and register it in the
//! Remote as an external integration with the URL `ws://<address of this computer>:9105`.

use std::sync::{Arc, Mutex};

use image::{DynamicImage, ImageFormat, Rgb, RgbImage};
use tracing::info;
use ucr_integration::artwork::{ArtworkSource, ArtworkStore, PlayerArtwork};
use ucr_integration::entity::{
    CommandError, CommandHandler, EntityHandle, MediaPlayer, MediaPlayerCommand,
    MediaPlayerFeature, MediaPlayerState, MediaPlayerUpdate,
};
use ucr_integration::media::{BrowseRequest, BrowseResult, MediaBrowser, MediaItem};
use ucr_integration::setup::{Field, Form};
use ucr_integration::{DriverMetadata, Error, Integration};

/// The albums of the jukebox: title, artist and the color of the cover.
const ALBUMS: [(&str, &str, [u8; 3]); 3] = [
    ("Morning Tide", "The Foobar Quartet", [200, 80, 40]),
    ("Night Shift", "Acme Big Band", [40, 80, 200]),
    ("Small Hours", "Duo Example", [60, 160, 90]),
];

/// The cover of an album, as the jukebox sends it: a PNG image.
fn cover(album: usize) -> Vec<u8> {
    let pixels = RgbImage::from_pixel(600, 600, Rgb(ALBUMS[album].2));
    let mut bytes = std::io::Cursor::new(Vec::new());
    // Drawing into memory does not fail.
    let _ = DynamicImage::ImageRgb8(pixels).write_to(&mut bytes, ImageFormat::Png);
    bytes.into_inner()
}

/// Where the cover of an album comes from. The key names the image: the same album gives the
/// cached image, also after a restart.
fn source(album: usize) -> ArtworkSource {
    let drawn = ArtworkSource::from(cover(album)).with_key(format!("album/{album}"));
    match std::env::var("ACME_COVER_URL") {
        // A download, and the drawn cover if it fails.
        Ok(url) if album == 0 => ArtworkSource::from(url).or(drawn),
        _ => drawn,
    }
}

/// The player: it switches the album and answers what a Remote browses.
#[derive(Clone)]
struct Jukebox {
    artwork: ArtworkStore,
    /// The cover of the player; set once the player is added.
    covers: Arc<Mutex<Option<PlayerArtwork>>>,
    album: Arc<Mutex<usize>>,
}

impl Jukebox {
    /// Plays an album: the title at once, the cover when it is loaded.
    async fn play(&self, player: &EntityHandle<MediaPlayer>, album: usize) {
        let (title, artist, _) = ALBUMS[album];
        info!("playing {title}");
        *self.album.lock().unwrap() = album;
        let update = MediaPlayerUpdate::new()
            .state(MediaPlayerState::Playing)
            .title(title)
            .artist(artist);
        player.update(update).await.ok();
        // Returns at once: a slow cover of the previous album never replaces this one.
        if let Some(covers) = self.covers.lock().unwrap().as_ref() {
            covers.show(source(album));
        }
    }
}

impl CommandHandler<MediaPlayer> for Jukebox {
    async fn command(
        &self,
        player: &EntityHandle<MediaPlayer>,
        command: MediaPlayerCommand,
    ) -> Result<(), CommandError> {
        let album = *self.album.lock().unwrap();
        let next = match command {
            MediaPlayerCommand::Next => (album + 1) % ALBUMS.len(),
            MediaPlayerCommand::Previous => (album + ALBUMS.len() - 1) % ALBUMS.len(),
            MediaPlayerCommand::PlayMedia { media_id, .. } => {
                let number = media_id.strip_prefix("album/").and_then(|n| n.parse().ok());
                number
                    .filter(|number| *number < ALBUMS.len())
                    .ok_or_else(|| CommandError::NotFound(format!("no album {media_id}")))?
            }
            _ => return Err(CommandError::NotImplemented("not in this example".into())),
        };
        self.play(player, next).await;
        Ok(())
    }
}

impl MediaBrowser for Jukebox {
    async fn browse(&self, request: BrowseRequest) -> Result<BrowseResult, CommandError> {
        let (offset, limit) = (request.paging.offset(), request.paging.limit as usize);
        let albums = (0..ALBUMS.len()).skip(offset).take(limit).map(|number| {
            let (title, artist, _) = ALBUMS[number];
            MediaItem::new(format!("album/{number}"), title)
                .artist(artist)
                .media_class("album")
                .playable()
                // Deferred: the page is answered at once, the image loads when it is shown.
                .artwork(&self.artwork.defer(source(number)))
        });
        let root = MediaItem::new("root", "Albums")
            .media_class("directory")
            .items(albums);
        Ok(BrowseResult::new(root).total(ALBUMS.len() as u32))
    }
}

#[tokio::main]
async fn main() -> Result<(), Error> {
    ucr_integration::logging::init();
    // Downloads over https need a crypto provider. An error means one is installed already.
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();

    let metadata = DriverMetadata::new(
        "artwork-example",
        "Artwork example",
        env!("CARGO_PKG_VERSION"),
    )?
    // Its own port, so that several examples can run and be configured at once.
    .with_port(9105)
    // The intro page of the setup: the Remote keeps it until the version changes, so it
    // only says what the example does.
    .with_setup_form(Form::new("Artwork example").field(Field::label(
        "info",
        "About this example",
        "A jukebox with the cover of the playing album, and a library with a cover for every album.",
    )));
    let integration = Integration::builder(metadata).bind().await?;
    info!("listening on {}", integration.local_addr());

    let handle = integration.handle();
    let jukebox = Jukebox {
        artwork: handle.artwork(),
        covers: Arc::default(),
        album: Arc::default(),
    };
    let player = MediaPlayer::entity("media_player.jukebox", "Acme Jukebox")
        .with_features([
            MediaPlayerFeature::Next,
            MediaPlayerFeature::Previous,
            MediaPlayerFeature::MediaTitle,
            MediaPlayerFeature::MediaArtist,
            MediaPlayerFeature::MediaImageUrl,
            MediaPlayerFeature::PlayMedia,
            MediaPlayerFeature::BrowseMedia,
        ])
        .with_attributes(MediaPlayerState::On);
    let player = handle.add_media_player(player, jukebox.clone()).await?;
    *jukebox.covers.lock().unwrap() = Some(handle.artwork().for_player(&player));
    jukebox.play(&player, 0).await;

    // Until Ctrl-C or SIGTERM.
    integration.run_until_shutdown().await
}
