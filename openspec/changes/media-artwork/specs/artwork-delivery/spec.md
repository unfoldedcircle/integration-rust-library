# Spec Delta

## Purpose

Gives each Remote the artwork a driver reports in a form that Remote can show, without the driver
having to know its own address or how the Remote gets images.

## ADDED Requirements

### Requirement: Values set by the driver are left alone
The driver SHALL send an image URL, data URI or icon that the driver code set itself exactly as it was
set, whether or not the artwork functions are used.

#### Scenario: A URL of the device
- **WHEN** a driver that also uses artwork of the library reports the image URL `http://192.0.2.5/cover.jpg?t=1`
- **THEN** the Remote receives `http://192.0.2.5/cover.jpg?t=1` and the library does not download it

### Requirement: Artwork is sent as a URL the Remote can reach
Artwork in the cache SHALL be sent to a Remote as a URL on the listener the Remote is connected to: `http`, or
`https` for a secure listener, with the host and port from the `Host` header of its connection request.
Without a usable header it SHALL be the local address of the connection. Each Remote SHALL get its own
URL.

#### Scenario: Two Remotes on different addresses
- **WHEN** one Remote is connected through `127.0.0.1:9090` and another through `nas.example:9999`
- **THEN** the first receives a URL that starts with `http://127.0.0.1:9090/` and the second one that starts with `http://nas.example:9999/`

#### Scenario: A mapped port
- **WHEN** a driver listens on port 9090 in a container and a Remote connects through the mapped port 19090 of the host
- **THEN** the URL the Remote receives has the address and port of the host

### Requirement: The base of artwork URLs can be set
A driver SHALL be able to set the base of its artwork URLs: an http or https URL with a host, and
optionally a port and a path. Every Remote SHALL then get URLs that start with it, whatever address it
is connected to. A base of another form SHALL make starting fail with an error that names the setting.

#### Scenario: Behind a reverse proxy
- **WHEN** a driver sets the base `https://nas.example:8443/driver` and a Remote is connected through another address
- **THEN** the Remote receives URLs that start with `https://nas.example:8443/driver/artwork/`

#### Scenario: Not a URL
- **WHEN** a driver sets the base `nas.example`
- **THEN** starting fails with an error that names the setting

### Requirement: The URL changes with the artwork only
The URL of an artwork SHALL stay the same for the same source, also after a restart of the driver on the
same address, and SHALL be different for a source with another key. Reporting the same artwork again
SHALL send nothing.

#### Scenario: The same artwork again
- **WHEN** a driver reports the artwork of a source twice
- **THEN** the Remote receives one `entity_change`

### Requirement: The driver serves its artwork
A GET or HEAD request for the URL of an artwork SHALL be answered with the image, its content type,
its length and permission to cache it for a day. An unknown artwork SHALL be answered with 404, and one
that cannot be loaded with 502 and without permission to cache. A fallback that stands in for a failed
source SHALL be sent without permission to cache.

#### Scenario: A Remote downloads the artwork
- **WHEN** a Remote requests the URL it received
- **THEN** it receives the image with status 200 and the content type `image/jpeg` or `image/png`

#### Scenario: An unknown artwork
- **WHEN** a client requests the path of an artwork that does not exist
- **THEN** it receives 404

### Requirement: Only artwork is served
The driver SHALL serve only images that were loaded or deferred as artwork, SHALL NOT list them, and
SHALL NOT take a file name or an address to download from a request. The name of an artwork SHALL NOT
contain its source. Images SHALL be served without the token of the driver, because a Remote downloads
them without it.

#### Scenario: A path outside the cache
- **WHEN** a client requests `/artwork/../config.json`
- **THEN** it receives 404

### Requirement: A driver can choose base64
A driver SHALL be able to choose that its artwork is sent as a base64 data URI instead of a URL. The
JPEG or PNG image SHALL be sent as it is, or as a JPEG image if it is over 128 KiB. Loading an image that
is still over 128 KiB SHALL fail as too large, so the driver can show its own. Deferred artwork has no
base64 form: the attribute SHALL be sent as `null` and a warning logged.

#### Scenario: Base64 chosen
- **WHEN** a driver that chose base64 loads and reports artwork
- **THEN** `media_image_url` is a data URI of the image

#### Scenario: An icon with transparency
- **WHEN** a driver that chose base64 loads and reports a small PNG icon with transparent pixels
- **THEN** `media_image_url` starts with `data:image/png;base64,` and the icon keeps its transparency

#### Scenario: Too large for base64
- **WHEN** a driver that chose base64 loads an image that is over 128 KiB also as a JPEG image
- **THEN** the load fails as too large and no attribute is changed

### Requirement: All sizes are sent only as URLs
When the driver turns on all sizes, reporting artwork SHALL also set the small, medium and large image,
each the URL of an image scaled to its preferred size. By default only `media_image_url` SHALL be set.
With base64, only `media_image_url` SHALL be set and the other sizes SHALL be
`null`.

#### Scenario: All sizes
- **WHEN** a driver with all sizes turned on reports artwork
- **THEN** the Remote receives four URLs, and the one in `media_image_url_small` serves an image of at most 60 x 60 pixels

#### Scenario: All sizes and base64
- **WHEN** a driver with all sizes turned on chose base64 and reports artwork
- **THEN** the `entity_change` contains the image data once
