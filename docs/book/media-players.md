# Media players

A media player is a device that plays audio or video: a receiver, a TV, a streaming box, a speaker. It has more
features, attributes and commands than any other entity, it reports a play position, and a Remote can browse and
search its media. This chapter shows what is special about it. [Entities](entities.md) explains what all entities
share: adding them, updates, command handlers and errors.

The example [`media_browse`](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/crates/ucr-integration/examples/media_browse.rs)
is a media player whose library of albums can be browsed and searched.

## Defining a media player

`MediaPlayer::entity(id, name)` defines a media player without features. From the crate documentation:

```rust
use ucr_integration::entity::{
    MediaPlayer, MediaPlayerDeviceClass, MediaPlayerFeature, MediaPlayerState, MediaPlayerUpdate,
};

let receiver = MediaPlayer::entity("media_player.receiver", "Receiver")
    .with_features([
        MediaPlayerFeature::OnOff,
        MediaPlayerFeature::Volume,
        MediaPlayerFeature::VolumeUpDown,
        MediaPlayerFeature::MuteToggle,
        MediaPlayerFeature::SelectSource,
        MediaPlayerFeature::MediaTitle,
    ])
    .with_device_class(MediaPlayerDeviceClass::Receiver)
    .with_simple_commands(["ZONE2_ON", "ZONE2_OFF"])
    .with_attributes(
        MediaPlayerUpdate::new()
            .state(MediaPlayerState::On)
            .volume(35)
            .source_list(["TV", "Bluetooth"])
            .source("TV"),
    );
```

| Method | Sets |
| --- | --- |
| `with_features(features)` | the `MediaPlayerFeature`s, replacing the ones set before; the Remote offers the controls of the features and shows the attributes that belong to them |
| `with_device_class(class)` | `Receiver`, `SetTopBox`, `Speaker`, `StreamingBox` or `Tv`; the Remote may show another icon for it |
| `with_simple_commands(names)` | commands of the device that no feature covers, see [Commands](#commands) |
| `with_volume_steps(steps)` | how many volume levels the device has, from 2 to 100; the default is 100 |
| `with_stable_ids(browse, search)` | whether the ids of browsing and searching stay valid, see [Browsing](#browsing-and-searching-media) |

A volume step count outside 2 to 100, or a simple command with an invalid name, makes the add fail with
`Error::InvalidEntity`.

### The attributes

`MediaPlayerUpdate` reports the attributes. Only what is set is sent, and a `MediaPlayerState` can be used wherever an
update is expected:

| Method | Attribute |
| --- | --- |
| `state(state)` | `On`, `Off`, `Playing`, `Paused`, `Standby`, `Buffering`, `Unavailable` or `Unknown` |
| `volume(level)`, `muted(bool)` | the volume from 0 to 100 (a larger value is sent as 100), and mute |
| `position(seconds)`, `position_at(seconds, time)`, `position_updated_at(time)` | the play position and the time it was read, see [The play position](#the-play-position) |
| `duration(seconds)` | the duration of the media |
| `title`, `artist`, `album`, `playlist` | what is playing |
| `media_id(id)`, `media_type(type)` | the id the device knows the media by, and its type, such as `music`, `video`, `movie` or `tv_show` |
| `image_url(url)` | the image of the media: a URL the Remote can fetch, or a data URI with a base64 image; prefer a URL |
| `image_url_small`, `image_url_medium`, `image_url_large` | the image in several sizes, instead of `image_url` |
| `repeat(mode)`, `shuffle(bool)` | `RepeatMode::Off`, `All` or `One`, and shuffle |
| `source(name)`, `source_list(names)` | the selected input source, and the ones that can be selected |
| `sound_mode(name)`, `sound_mode_list(names)` | the selected sound mode, and the ones that can be selected |
| `play_media_actions(actions)` | the `PlayAction`s that play media supports; a player with `PlayMediaAction` must report them |
| `search_media_classes(classes)` | the media classes a search can be limited to, for `SearchMediaClasses` |

From the crate documentation:

```rust
let now_playing = MediaPlayerUpdate::new()
    .state(MediaPlayerState::Playing)
    .title("So What")
    .artist("Miles Davis")
    .album("Kind of Blue")
    .duration(562)
    .position(0);
```

### Clearing the media

An attribute that is not set in an update keeps its value. To take a value away, clear it: the update sends `null`, and
the Remote no longer shows a value.

| Method | Clears |
| --- | --- |
| `clear_media()` | everything that describes the media: the position and its time, the duration, the title, artist, album and playlist, the id and type, and the images |
| `clear_position()` | the position and its time, so that the Remote stops counting, such as for a live stream |
| `clear_duration()` | the duration |

Use `clear_media` when the player stopped, or plays something it cannot describe. A value set before the clear in the
same update is cleared as well; one set after it is kept:

```rust
let stopped = MediaPlayerUpdate::new().state(MediaPlayerState::On).clear_media();
```

## Commands

The handler gets a `MediaPlayerCommand`. The library parses it before the handler runs, and answers a missing or
invalid parameter with a bad request (400): `volume` above 100, an unknown repeat mode, a seek without a position.

| Command | Parameter |
| --- | --- |
| `On`, `Off`, `Toggle` | |
| `PlayPause`, `Stop`, `Previous`, `Next`, `FastForward`, `Rewind` | |
| `Seek { position }` | the position in seconds |
| `Volume(level)` | a level from 0 to 100 |
| `VolumeUp`, `VolumeDown`, `MuteToggle`, `Mute`, `Unmute` | |
| `Repeat(mode)`, `Shuffle(bool)` | the `RepeatMode`, and on or off |
| `ChannelUp`, `ChannelDown` | |
| `CursorUp`, `CursorDown`, `CursorLeft`, `CursorRight`, `CursorEnter`, `Back` | |
| `Digit(n)` | a number key, 0 to 9 |
| `FunctionRed`, `FunctionGreen`, `FunctionYellow`, `FunctionBlue` | |
| `Home`, `Menu`, `ContextMenu`, `Guide`, `Info`, `Settings` | |
| `SelectSource(name)`, `SelectSoundMode(name)` | one of the reported sources or sound modes |
| `Record`, `MyRecordings`, `Live`, `Eject`, `OpenClose`, `AudioTrack`, `Subtitle` | |
| `PlayMedia { media_id, media_type, action }` | an item, usually one browsing returned; `action` `None` means now |
| `ClearPlaylist` | |
| `Join { members }`, `Unjoin`, `UnjoinMembers { members }`, `SetGroup { members }` | see [speaker groups](#speaker-groups) |
| `GroupVolume(level)`, `GroupVolumeUp`, `GroupVolumeDown`, `GroupMuteToggle`, `GroupMute`, `GroupUnmute` | see [speaker groups](#speaker-groups) |
| `Simple(name)` | a simple command of the entity |

`Seek`, `PlayMedia`, `Join`, `UnjoinMembers` and `SetGroup` may get more fields later, so match them with `..`. The library does not check a command
against the features of the entity: a handler answers what it does not support with `CommandError::NotImplemented`.

A command id that is not a command of the Integration API reaches the handler as `Simple`, with its name. This is how
the commands of `with_simple_commands` arrive. A name has uppercase letters, digits and the characters
`/_.:+#*°@%()?-`; the Integration API states up to 20 characters, and the library takes a longer name, up to 60, with
a warning. Since any unknown id arrives as `Simple`, answer a name the driver does not know with `NotImplemented`.
From [`tests/media.rs`](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/crates/ucr-integration/tests/media.rs):

```rust
if matches!(&command, MediaPlayerCommand::Simple(name) if name != "ZONE2_ON") {
    return Err(CommandError::NotImplemented("no such command".into()));
}
```

A driver that maps names of its own to commands, such as the buttons of a device, can use the names of the Integration
API with `MediaPlayerCommand::from_name(name, params)`. It reads them as the library reads a command of a Remote, so
the driver keeps no list of its own:

```rust
assert_eq!(
    MediaPlayerCommand::from_name("play_pause", Default::default()),
    Ok(MediaPlayerCommand::PlayPause)
);
```

The way back is `name()`: the command id of the API, such as `play_pause`, for log lines and error texts, also of a
command the driver doesn't support. Every typed command has it, `SwitchCommand` and `RemoteCommand` as well; a simple
command is its name.

## Speaker groups

A player with the feature `Grouping` can play in sync with other players, as multi-room audio systems offer. The
Integration API for it is new and not released yet; a Remote that does not know it ignores the feature and the
attributes.

A driver reports two lists of `GroupMember`, a player with its entity id and a name:

```rust
handle
    .update(
        MediaPlayerUpdate::new()
            .group_members([
                GroupMember::new("media_player.living_room").with_name("Living room"),
                GroupMember::new("media_player.kitchen").with_name("Kitchen"),
            ])
            .group_candidates([GroupMember::new("media_player.bedroom").with_name("Bedroom")]),
    )
    .await?;
```

- `group_members` are the players of the group, this player included, with the leader first if the device has one.
  No players means the player is not grouped. Every player of a group reports the same members.
  A permanent group, a player that is a group of other players, reports its speakers and not itself. A member that
  cannot be removed is marked with `GroupMember::fixed`.
- `group_candidates` are the players that can be added to the group, without this player. The current members are not
  needed. The driver decides which players fit together. A Remote offers both lists to the user.
- **When a group changes, update every player that joined, left or stayed.** A Remote shows the group of each player
  from that player's own members.
- A player in these lists is any player the driver offers. A Remote does not need to have it configured: it shows the
  name of the `GroupMember` for a player it has not configured, and the name of the entity for a configured one.

The library sends all members and candidates given; the Remote limits their number. A name is cut to 64 characters, with
a warning.

The commands:

| Command | What the driver does |
| --- | --- |
| `Join { members }` | Adds the players to the group of this player. If it is not grouped, it keeps playing and the others follow it. Members that are in the group stay. |
| `Unjoin` | This player leaves its group. Not an error if it is not grouped. |
| `UnjoinMembers { members }` | Removes the players from the group of this player, which stays in it. A player of another group is ignored. |
| `SetGroup { members }` | Makes the group consist of this player and the players. Without players, this player plays alone. |

`members` are entity ids. The library answers a value that is not a list of texts with a bad request (400) and does not
check the number of players. They can be players the
Remote has not configured, so answer one the driver does not know with `CommandError::NotFound`. On the wire,
`Unjoin` and `UnjoinMembers` are the one command `unjoin`, without and with `group_members`.

A command can arrive at any player of a group, also at one that follows a leader. If the device only takes a change at
the leader or at the permanent group, send it there: the player must not leave its group to form a new one.

### The volume of a group

With the features `GroupVolume` and `GroupMute` a Remote controls all players of a group together. Every player of the
group reports the same `group_volume` and `group_muted`, and gets the commands `GroupVolume(level)`, `GroupVolumeUp`,
`GroupVolumeDown`, `GroupMuteToggle`, `GroupMute` and `GroupUnmute`. For a player that is not grouped, they are its own
volume and mute state. `volume` and `muted` stay those of the single player.

Neither the library nor the Remote calculates a group volume. For a device without one, the driver can do it. A good
choice is the volume of the loudest player that is switched on. A change moves every player in proportion, so that all
are at 0 when the group is at 0, and at 100 when it is at 100. `group_muted` is true if every player that can be muted
is.

## The play position

The position is a snapshot, valid at the time it was read. While the state is playing, the Remote counts on from it by
itself, so don't send it every second.

**When to send a new position.** Whenever it no longer follows from the last one:

- when playback starts, pauses or resumes;
- after a seek, fast forward or rewind;
- when a new media item starts, also at 0 again;
- when buffering ends.

Send the state in the same update if it changed too. While playback goes on, a position every 10 to 60 seconds
corrects the drift between the player and the Remote; more often only costs energy.

**The time.** The time is when the position was read, on the clock of the host the driver runs on:

| Method | Takes |
| --- | --- |
| `position(seconds)` | the position alone; the library adds the time, see below |
| `position_at(seconds, time)` | the position with the time as a `SystemTime`: `SystemTime::now()` when the device answered, not when the update is sent, if the two differ |
| `position_updated_at(time)` | the time as an RFC 3339 date and time in UTC, preferably with milliseconds, such as `2026-12-11T10:00:00.000Z` |

`position_at` sends the time in RFC 3339 in UTC with milliseconds. A new time restarts the count, also at the same
position, such as 0 for the next track.

A device that reports the time of its position on its own clock needs a conversion first, for example the current time
minus the age of the position. Don't forward the device's value.

Change the time only when the position was read again, not when another attribute such as the volume changes: the
position would be shown too far back. Leave the time out when it is not known, rather than estimating it.

**What the library does.** A new position without its time is sent with the time the library received it, and so is
the same position with a new state: a player that resumes where it paused counts from the resume. The same position
with the same state gets no new time. The library always sends the position and its time together, and it never
changes the values the driver reports: a Remote that reads the entity states later gets the position and the time as
they were reported.

**The clock.** Both the time of `position_at` and the time the library adds come from the clock of the driver's host.
Keep that clock in sync, for example with NTP. From Integration API 0.21.1 on, the Remote corrects a constant
difference to the clock of a driver on another host, but a clock that jumps makes the shown position jump.

In the example `media_browse`, playing a track is a new item, so the update has the position 0 and no time:

```rust
MediaPlayerUpdate::new()
    .state(MediaPlayerState::Playing)
    .title(tracks[number])
    .artist(artist)
    .album(album_title)
    .duration(TRACK_LENGTH)
    .position(0)
```

## Browsing and searching media

To let a Remote browse and search the media of a player, add it with `add_media_player` instead of `add_entity`. Both
`IntegrationHandle` and `DeviceHandle` have it. The handler implements `CommandHandler<MediaPlayer>` and also
`MediaBrowser` of the module `ucr_integration::media`, and the Remote plays an item with `PlayMedia`. Give the player
the features `BrowseMedia` and `SearchMedia`, and `PlayMedia` for the play command. From the example `media_browse`:

```rust
integration
    .handle()
    .add_media_player(player, Player)
    .await?;
```

A media player added with `add_entity` has no browser: a browse or search request for it is answered as not
implemented (501).

### The browser

`MediaBrowser` has two functions:

| Function | Returns |
| --- | --- |
| `browse(request)` | a `BrowseResult`: the top level when `request.media_id` is `None`, the named item otherwise, with the requested page of its children |
| `search(request)` | a `SearchResult`: the requested page of the items that match `request.query`; the default answers as not implemented (501) |

A `MediaItem` has an id the device knows it by and a title, and is built like an update:

```rust
let album = MediaItem::new("album-7", "Kind of Blue")
    .artist("Miles Davis")
    .media_class("album")
    .media_type("album")
    .thumbnail("http://host/covers/7.jpg")
    .browsable()
    .playable();
```

`browsable`, `playable` and `searchable` say what the Remote can do with the item. `media_class` chooses how the
Remote shows it, such as `album`, `directory` or `track`. `media_type` comes back with the id when the item is browsed
or played. `subtitle` and `duration` are optional too.

The browse of the example `media_browse` returns the albums at the top level, and the tracks of an album:

```rust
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
```

An error is sent to the Remote with its status code, as for a command: `NotFound` (404) for an unknown id.

### Paging

The Remote asks for a page. `request.paging` has the `page`, starting with 1, and the `limit`, the number of items of
a page; `offset()` is the number of items before the page. A request without paging asks for page 1 with 10 items. A
limit over 100 is taken as 100, and a request for page 0 or for no items is answered as a bad request (400).

Return only the requested page, and set the total number of items with `total`, so that the Remote knows whether there
are more pages. The library sends at most `limit` items and leaves out the rest with a warning.

### What the library checks

The library sends an item in the shape the Integration API defines, and logs a warning for each item it changes or
leaves out:

- An item without a title, or with an id over 255 characters, is not sent. If it is the browsed item itself, the
  request fails with 500.
- A title, subtitle, artist or album over 255 characters is cut to 255. A class or type over 255 characters, or a
  thumbnail over 32768, is not sent.
- Only the browsed item has children: the children of a child and of search results are not sent.

### Stable ids

`request.stable_ids` says that the Remote will store the ids of the result, for example in a shortcut. Return ids that
stay valid, or say with `with_stable_ids` that there are none. `StableIds::Always`, `OnRequest` (the ids stay valid
when the request asks for it) or `Never`, once for browsing and once for searching. Without the option, both always
return stable ids.

### Calls and limits

The library calls the browser on a task of its own, several at a time if a Remote sends several requests, and it
keeps answering other requests and commands meanwhile. It runs at most 16 browse and search requests at a time, and
answers more with 503. A call that takes longer than the command timeout (10 seconds unless
`IntegrationBuilder::command_timeout` sets another) is dropped and answered with 408. A panic is answered with 500.

## Testing

`BrowseRequest::new()`, `SearchRequest::new(query)` and `Paging::new(page, limit)` build requests outside the library,
so a unit test calls the browser directly. Their fields can be changed:

```rust
let mut browse = BrowseRequest::new();
browse.media_id = Some("album-7".into());
assert_eq!(browse.paging, Paging::new(1, 10));
assert_eq!(SearchRequest::new("blue").query, "blue");
```

To test what a Remote gets, run the driver against `RemoteSimulator`, as [Testing a driver](testing.md) shows.
`browse_media` and `search_media` are requests; the answers are `media_browse` and `media_search`. From
[`tests/media.rs`](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/crates/ucr-integration/tests/media.rs),
where `browse` is a helper of the test that adds the entity id to the data:

```rust
// The second page of two.
let page = browse(json!({ "paging": { "page": 2, "limit": 2 } }));
let response = remote.request("browse_media", page).await.unwrap();
assert_eq!(
    response["msg_data"]["pagination"],
    json!({ "page": 2, "limit": 1, "count": 3 })
);
```

The `limit` of the pagination in the answer is the number of items it returns, and `count` is the total.

The same file tests the position. A new position without a time arrives with the time the library added:

```rust
player
    .update(MediaPlayerUpdate::new().position(0))
    .await
    .unwrap();
let change = remote.expect_event("entity_change").await.unwrap();
let attributes = &change["msg_data"]["attributes"];
assert_eq!(attributes["media_position"], 0);
```
