## ADDED Requirements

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
