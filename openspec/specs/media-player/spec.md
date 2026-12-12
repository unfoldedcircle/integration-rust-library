# media-player Specification

## Purpose

Gives a driver a typed media player entity and lets a Remote browse and search the media of the
device behind it.

## Requirements

### Requirement: A media player is defined and updated with typed values
The definition of a media player SHALL be sent to a Remote with the feature names, device
class and options of the Integration API, and an update with its attribute names and value
formats, containing only the attributes the driver set.

#### Scenario: Now playing
- **WHEN** a driver reports the state playing, a title, an artist, a position and a duration
- **THEN** the kept attributes are `state: PLAYING`, `media_title`, `media_artist`, `media_position` and `media_duration` with those values

### Requirement: Media player commands arrive typed
The handler of a media player SHALL receive every command of the Integration API as a typed
command with its parameters: seek with a position in seconds, volume with a level from 0 to 100,
repeat with a mode, shuffle with a flag, source and sound mode with a name, the digits with their
number, and play media with a media id, a media type and an optional action. A command with an
invalid or missing parameter SHALL be answered with code 400.

#### Scenario: Setting the volume
- **WHEN** a Remote sends `volume` with `volume: 35` for a media player
- **THEN** the handler receives the command to set the volume to 35

#### Scenario: A volume out of range
- **WHEN** a Remote sends `volume` with `volume: 150`
- **THEN** it receives `result` with code 400 and the handler is not called

### Requirement: Simple commands reach the handler by name
A command id that is not a command of the Integration API SHALL reach the handler of a media
player as a simple command with that id, so that the commands a driver lists in the
`simple_commands` option can be executed.

#### Scenario: A command of the device
- **WHEN** a Remote sends the command id `MY_RECORDINGS_MENU` for a media player
- **THEN** the handler receives the simple command `MY_RECORDINGS_MENU`

### Requirement: A Remote browses the media of a player
The driver SHALL hand a `browse_media` request for a media player that has a media browser
to that browser, with the media id and type to browse (none for the top level), whether stable
ids are wanted, and the page and limit of the request or else page 1 and limit 10. A limit over
100 SHALL be taken as 100. It SHALL answer with a `media_browse` response that contains the item
the browser returns and a pagination.

#### Scenario: The top level
- **WHEN** a Remote sends `browse_media` without a media id and the browser returns a directory with two children
- **THEN** it receives `media_browse` with the directory, its two children and pagination page 1, limit 2

#### Scenario: A large page
- **WHEN** a Remote sends `browse_media` with limit 500
- **THEN** the browser is asked for 100 items

### Requirement: A Remote searches the media of a player
The driver SHALL hand a `search_media` request to the media browser of the player, with the
query, the scope, the media classes of the filter and the paging, and answer with a
`media_search` response that contains the items the browser returns and the pagination. A
browser that does not implement search SHALL make the request be answered with code 501.

#### Scenario: A search
- **WHEN** a Remote sends `search_media` with the query "miles" and the browser returns three items
- **THEN** it receives `media_search` with the three items

### Requirement: Browsing fails cleanly
A browse or search request for an entity that does not exist SHALL be answered with code
404, for an entity without a media browser with code 501, with invalid data with code 400, when
the browser returns an error with the code of the error, when it panics with code 500, and when
it does not finish within the command timeout with code 408. While a browser runs, the driver
SHALL keep answering other requests.

#### Scenario: A player without a browser
- **WHEN** a Remote sends `browse_media` for a media player that was added without a media browser
- **THEN** it receives `result` with code 501

#### Scenario: A slow browser
- **WHEN** a browser takes longer than the command timeout
- **THEN** the Remote receives `result` with code 408

### Requirement: Concurrent browsing is bounded
The driver SHALL run at most 16 browse and search requests at a time and answer further
ones with code 503.

#### Scenario: Too many requests
- **WHEN** 16 browse requests are running and another arrives
- **THEN** it is answered with code 503 at once

### Requirement: A kept position is counted on while the media plays
When the driver sends attributes of a media player that it kept, in `entity_states` or in
the `entity_change` events after standby, and the state of the entity is `PLAYING`, it SHALL
send `media_position` increased by the whole seconds since the position, the state or
`media_position_updated_at` of the entity last changed, and at most `media_duration` if the
entity has one. The attributes the driver reported SHALL stay as they are.

#### Scenario: Entity states after a minute
- **WHEN** the driver reported `PLAYING` at position 100 and a Remote requests the entity states 60 seconds later
- **THEN** the response has `media_position` 160

#### Scenario: The media is paused
- **WHEN** the driver reported `PAUSED` at position 100 and a Remote requests the entity states 60 seconds later
- **THEN** the response has `media_position` 100

#### Scenario: The end of the media
- **WHEN** the driver reported `PLAYING` at position 100 of 120 seconds and a Remote wakes up 60 seconds later
- **THEN** the `entity_change` has `media_position` 120

### Requirement: A position that is counted on has the time of the send
When the driver sends a `media_position` that it counted on and the entity has
`media_position_updated_at`, it SHALL send the time of the send as
`media_position_updated_at`.

#### Scenario: A position with its time
- **WHEN** the driver reported `PLAYING` at position 100 with `media_position_updated_at` and a Remote requests the entity states 60 seconds later
- **THEN** the response has `media_position` 160 and the current time as `media_position_updated_at`

### Requirement: The position and its time are sent together
When the driver changes `media_position` or `media_position_updated_at` of a media player
that has both, the `entity_change` SHALL contain both.

#### Scenario: Only the time changed
- **WHEN** the driver reports the position 0 again with a new `media_position_updated_at`
- **THEN** the `entity_change` has `media_position` 0 and the new `media_position_updated_at`

### Requirement: Media items are sent with one level of children
The driver SHALL send the children of a browsed item, and SHALL leave out, with a warning, the
children of those children and of search results.

#### Scenario: A child with children
- **WHEN** a browser returns an item whose child has children of its own
- **THEN** the Remote receives the child without its children

### Requirement: Every attribute and option of a media player can be set
A driver SHALL be able to set the image of the media in three sizes, the supported play media
actions, the media classes of a search filter, and the stable id support of browsing and
searching, in the formats of the Integration API.

#### Scenario: Play actions
- **WHEN** a driver reports the play actions play now and add to queue
- **THEN** the attribute `play_media_action` is `["PLAY_NOW", "ADD_TO_QUEUE"]`

#### Scenario: Stable ids on request
- **WHEN** a driver defines a player whose browsing returns stable ids on request and whose search always does
- **THEN** the option `stable_id_support` is 6

### Requirement: Browse and search requests can be built for tests
A driver SHALL be able to build a browse request, a search request and their paging outside
the library, to call its media browser in its own tests.

#### Scenario: A test of a browser
- **WHEN** a driver builds a browse request with default paging
- **THEN** it asks for page 1 with 10 items

### Requirement: The pagination counts the returned items
The pagination of a `media_browse` or `media_search` response SHALL have the page of the
request, the number of items it returns as `limit`, and the total the browser gave as `count`.

#### Scenario: The last page
- **WHEN** a Remote asks for page 2 with limit 2 and the browser returns the one item that is left, of 3
- **THEN** the pagination is page 2, limit 1, count 3
