## MODIFIED Requirements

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

## ADDED Requirements

### Requirement: The pagination counts the returned items
The pagination of a `media_browse` or `media_search` response SHALL have the page of the
request, the number of items it returns as `limit`, and the total the browser gave as `count`.

#### Scenario: The last page
- **WHEN** a Remote asks for page 2 with limit 2 and the browser returns the one item that is left, of 3
- **THEN** the pagination is page 2, limit 1, count 3
