# Spec Delta

## ADDED Requirements

### Requirement: Artwork of the library can be reported for a media player
A media player update SHALL be able to carry artwork of the library, next to its other values. It SHALL
set the image attributes in `entity_change` and `entity_states`, and clearing the media SHALL clear
them.

#### Scenario: A new track with its cover
- **WHEN** a driver reports a title and artwork in one update
- **THEN** the Remote receives one `entity_change` with `media_title` and `media_image_url`

#### Scenario: After a reconnect
- **WHEN** a Remote reconnects through another address of the driver and requests the entity states
- **THEN** `media_image_url` has the address it is connected to now

### Requirement: Media items can have artwork of the library
A media item SHALL be able to have artwork of the library as its thumbnail, in browse and search
answers alike.

#### Scenario: A search result with artwork
- **WHEN** a search returns an item with artwork of the library
- **THEN** its `thumbnail` is a URL on the address the Remote is connected to
