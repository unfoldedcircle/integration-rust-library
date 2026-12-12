## MODIFIED Requirements

### Requirement: A Remote browses the media of a player
The driver SHALL hand a `browse_media` request for a media player that has a media browser
to that browser, with the media id and type to browse (none for the top level), whether stable
ids are wanted, and the page and limit of the request or else page 1 and limit 10. A limit over
100 SHALL be taken as 100. It SHALL answer with a `media_browse` response that contains the item
the browser returns and a pagination with that page and limit and the total the browser gave.

#### Scenario: The top level
- **WHEN** a Remote sends `browse_media` without a media id and the browser returns a directory with two children
- **THEN** it receives `media_browse` with the directory, its two children and pagination page 1, limit 10

#### Scenario: A large page
- **WHEN** a Remote sends `browse_media` with limit 500
- **THEN** the browser is asked for 100 items and the pagination says limit 100

## ADDED Requirements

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
