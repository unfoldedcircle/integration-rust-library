# Design

## Context

Current State Analysis, measured at commit `b3daf1a` (`feat/entity-kinds`):

- Nine typed kinds follow the pattern of `entity/switch.rs`; parameters are read with
  `entity/params.rs`. An unknown command id is `CommandError::NotImplemented` in every kind.
- `browse_media` and `search_media` are answered as unsupported (`engine/core.rs`, the last arm
  of `Core::request`).
- Driver code that answers a request runs in a command lane (`entity/worker.rs`), one command at
  a time per lane, and reports through `Input::CommandFinished`, which is answered with a
  `result` response.
- A voice assistant is added through `Executor::Voice`, next to `Executor::Lane`
  (`engine/mod.rs`).
- 202 unit tests, 85 end-to-end tests.

`uc_api` has the name enums of the media player and serde types for browse and search. Its
`MediaContentType` and `MediaClass` are open enums with a string fallback.

## Goals / Non-Goals

**Goals:**

- All commands of the Integration API typed; device-specific simple commands still possible.
- Browsing does not wait behind commands, and commands not behind browsing.

**Non-Goals:**

- Caching or paging on behalf of the driver: the browser gets the page and returns it.
- Artwork hosting. A driver reports URLs or data URIs.
- `media_position_updated_at` computed by the library: the driver sets it if it has it.

## Decisions

### Public API

```rust
// ucr_integration::entity
pub struct MediaPlayer;              // MediaPlayer::entity(id, name)
impl Entity<MediaPlayer> { with_features(..), with_device_class(..), with_simple_commands(..), with_volume_steps(u8) }
pub enum MediaPlayerCommand { On, Off, Toggle, PlayPause, Stop, Previous, Next, FastForward, Rewind,
    Seek { position: u32 }, Volume(u8), VolumeUp, VolumeDown, MuteToggle, Mute, Unmute,
    Repeat(RepeatMode), Shuffle(bool), ChannelUp, ChannelDown, CursorUp, CursorDown, CursorLeft,
    CursorRight, CursorEnter, Digit(u8), FunctionRed, FunctionGreen, FunctionYellow, FunctionBlue,
    Home, Menu, ContextMenu, Guide, Info, Back, SelectSource(String), SelectSoundMode(String),
    Record, MyRecordings, Live, Eject, OpenClose, AudioTrack, Subtitle, Settings,
    PlayMedia { media_id: String, media_type: Option<String>, action: Option<PlayAction> },
    ClearPlaylist, Simple(String) }
pub struct MediaPlayerUpdate;        // .state(..).volume(35).muted(false).title("..").artist("..") …

// ucr_integration::media
pub trait MediaBrowser: Send + Sync + 'static {
    fn browse(&self, request: BrowseRequest) -> impl Future<Output = Result<BrowseResult, CommandError>> + Send;
    fn search(&self, request: SearchRequest) -> impl Future<Output = Result<SearchResult, CommandError>> + Send; // default: not implemented
}
pub struct BrowseRequest { pub media_id: Option<String>, pub media_type: Option<String>, pub stable_ids: bool, pub paging: Paging }
pub struct SearchRequest { pub query: String, pub media_id, pub media_type, pub stable_ids, pub media_classes: Vec<String>, pub paging: Paging }
pub struct Paging { pub page: u32, pub limit: u32 }     // .offset() -> usize
pub struct MediaItem;                // MediaItem::new(id, title).media_class("album").browsable().playable().items([..])
pub struct BrowseResult;             // BrowseResult::new(item).total(42)
pub struct SearchResult;             // SearchResult::new(items).total(42)

impl IntegrationHandle {
    pub async fn add_media_player<H>(&self, entity: Entity<MediaPlayer>, handler: H) -> Result<EntityHandle<MediaPlayer>, Error>
        where H: CommandHandler<MediaPlayer> + MediaBrowser;
}   // and on DeviceHandle
```

A media player without browsing is added with `add_entity`, like any entity. One object is
handler and browser because both talk to the same device. Additive.

An unknown command id becomes `MediaPlayerCommand::Simple` and not an error: the
`simple_commands` option lets a driver define its own command ids, and only the driver knows
them.

### Browsing runs beside the lanes

`Core` knows which entities have a browser. For `browse_media` and `search_media` it validates
the request and emits `Effect::Browse { conn, req_id, entity_id, query }`. The engine keeps the
browser of each such entity (type-erased) and spawns a task per request that runs it inside
`catch_unwind` and the command timeout and reports `Input::MediaFinished`, which the core turns
into the response. The engine counts running requests and answers above 16 with 503.

Alternatives considered: browsing through the entity's command lane (rejected: a user who
scrolls a list would delay the volume buttons, and the response is not a `result`); no bound
(rejected: every queue is bounded).

### Wire

Requests are read with local lenient types (media type and media classes as strings). Items are
serialized from the library's `MediaItem`, with the field names of `BrowseMediaItem`. Pagination
is `{ page, limit, count }`, with `count` only if the browser gave a total.

### Bounds

| Bound | Default | When exceeded |
|---|---|---|
| Browse and search requests running | 16 | answered with 503 |
| Time for a browser | the command timeout (10 s, configurable) | answered with 408, the call is dropped |
| Limit of a page | as requested, 10 if not, at most 100 | a larger request is answered with 400 |

## Risks / Trade-offs

Failure Mode Analysis (message dispatch, task lifecycle):

- [A browser hangs] → deadline; the slot is freed.
- [A browser panics] → caught; 500.
- [A Remote floods browse requests] → 16 at a time, the rest 503.
- [The Remote disconnects while a browser runs] → the result is dropped by the core.
- [A browser returns more items than the limit] → sent as returned; the Remote may ignore the
  rest. The library does not cut silently.
- [The response is larger than a Remote accepts] → thumbnails as base64 make items large; the
  documentation of `MediaItem::thumbnail` says to prefer URLs.

## Migration Plan

Nothing to migrate. Verification target: unit tests for the kind (definition, updates, every
command), the request parsing and the response JSON, the core (input → effects); end-to-end
tests with the Remote simulator for browse, search and the failure cases. Default features.

## Open Questions

- `core-api`: the `x-response` of `search_media` names `media_browse`; should be `media_search`.
