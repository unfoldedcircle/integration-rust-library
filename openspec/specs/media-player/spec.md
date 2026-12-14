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

### Requirement: A new position without its time gets the time of receipt
When the driver reports a `media_position` of a media player without
`media_position_updated_at`, and the position differs from the kept one or the update changes
`state`, it SHALL send the time it received the position as `media_position_updated_at`, in
ISO 8601 with milliseconds in UTC. A position equal to the kept one with the same state SHALL
get no new time.

#### Scenario: A new position
- **WHEN** the driver reports `media_position` 0 without a time while the kept position is 100
- **THEN** the `entity_change` has `media_position` 0 and the time of receipt as `media_position_updated_at`

#### Scenario: The same position
- **WHEN** the driver reports `media_position` 100 without a time and a new volume while the kept position is 100
- **THEN** the `entity_change` has the volume only

#### Scenario: Resumed where it paused
- **WHEN** the driver reports `state` `PLAYING` and `media_position` 100 without a time while the kept state is `PAUSED` and the kept position is 100
- **THEN** the `entity_change` has the state, `media_position` 100 and the time of receipt as `media_position_updated_at`

### Requirement: The position is sent as reported
The driver SHALL send `media_position` and `media_position_updated_at` as the driver code
reported them, also in `entity_states` and in the `entity_change` events sent later.

#### Scenario: Entity states later
- **WHEN** the driver reported `PLAYING` at position 100 with a time and a Remote requests the entity states 10 minutes later
- **THEN** the response has `media_position` 100 and the reported time

### Requirement: The media of a player can be cleared
A media player update SHALL be able to clear everything that describes the media in one call:
the position and its time, the duration, the title, artist, album and playlist, the media id
and type, and the images, each sent as `null`. The position with its time and the duration
SHALL also be clearable on their own. A cleared position SHALL get no time of receipt.

#### Scenario: The player stops
- **WHEN** the driver reports a media player update with the state `ON` and the media cleared
- **THEN** the `entity_change` has the state and `null` for every attribute that describes the media

#### Scenario: A live stream
- **WHEN** the driver clears the position of a media player that had one
- **THEN** the `entity_change` has `null` for `media_position` and `media_position_updated_at`

### Requirement: Media items are sent within the limits of the API
The driver SHALL send a media item only with a title and an id of at most 255 characters. It
SHALL cut a title, subtitle, artist or album over 255 characters to 255, leave out a class or
type over 255 characters, a thumbnail over 32768 characters and an empty optional text, and log
a warning for each item it changes or leaves out. Lengths count characters.

#### Scenario: A thumbnail that is too large
- **WHEN** a browser returns an item with a thumbnail of 1 MB
- **THEN** the item is sent without the thumbnail and a warning is logged

#### Scenario: A child without a title
- **WHEN** a browser returns a child item with an empty title
- **THEN** the answer has the other children only

### Requirement: An answer that cannot be sent fails
When the browsed item itself has no title or an id over 255 characters, the driver SHALL answer
the request with code 500.

#### Scenario: The browsed item has no title
- **WHEN** a browser returns a browsed item with an empty title
- **THEN** the Remote receives `result` with code 500

### Requirement: An answer has at most the requested page
The driver SHALL send at most as many items as the request's page size, the children of a
browsed item and the items of a search alike, and log a warning when it leaves items out.

#### Scenario: A browser returns too many items
- **WHEN** a Remote asks for 5 items and the browser returns 20
- **THEN** the answer has the first 5 items and the pagination limit 5
