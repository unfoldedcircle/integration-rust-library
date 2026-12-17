## ADDED Requirements

### Requirement: Images are requested at the size the library needs
Before it downloads an image, the library SHALL rewrite the URL to ask for the normal size when a
size rule knows its server. Built-in rules SHALL cover Plex, Jellyfin and Emby, Google's image
servers and YouTube thumbnails, and a rule SHALL only lower a size the URL asks for. A driver SHALL
be able to add rules, which run first, and to turn the built-in ones off.

#### Scenario: A Plex poster
- **WHEN** a driver loads a Plex transcode URL with `width=1000` and `height=1500`
- **THEN** the server receives a request with `width=320` and `height=480`

#### Scenario: A smaller request
- **WHEN** a driver loads a Plex transcode URL with `width=200` and `height=300`
- **THEN** the server receives the URL unchanged

#### Scenario: Built-in rules off
- **WHEN** the driver turned the built-in rules off and loads a Plex transcode URL
- **THEN** the server receives the URL unchanged

### Requirement: A rewritten request falls back to the original
If the rewritten request fails, other than by a timeout or a busy downloader, the library SHALL
load the original URL. The image SHALL keep the name of its original URL or key. The driver's
headers and certificate choice SHALL go with the rewritten request only on the origin of the
original URL.

#### Scenario: The server refuses the size
- **WHEN** the rewritten request is answered with 404 and the original with an image
- **THEN** the driver gets the artwork, and the image is found in the cache by the original URL

#### Scenario: Another origin
- **WHEN** a rule of the driver rewrites a request with a token header to another host
- **THEN** that host receives the request without the token
