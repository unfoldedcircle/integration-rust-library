# Spec Delta

## Purpose

Lets a driver load, scale and cache the artwork of its media players with a few calls, within limits
that protect the memory and storage of the Remote.

## ADDED Requirements

### Requirement: Artwork is loaded from a URL or from bytes
A driver SHALL be able to load artwork from an http or https URL, from such a request with its own
headers, and from image bytes. Loading SHALL return artwork the driver can report, or an error that
says why the image cannot be used. An error SHALL NOT change any attribute.

#### Scenario: Bytes from the device
- **WHEN** a driver loads the bytes of a JPEG image
- **THEN** it gets artwork it can report for a media player

#### Scenario: Not an image
- **WHEN** a driver loads a URL that answers with an HTML page
- **THEN** it gets an error that says the format is not supported

### Requirement: Artwork fits the preferred size
Loaded artwork SHALL be a JPEG or PNG image that fits the preferred size with its aspect ratio kept. A
JPEG or PNG image that fits already SHALL be kept unchanged, and an image SHALL NOT be enlarged. An
image in another supported format SHALL be converted, to PNG if it has transparency and to JPEG
otherwise.

#### Scenario: A large image
- **WHEN** a driver loads a JPEG image of 3000 x 2000 pixels and the preferred size is 480 x 480
- **THEN** the artwork is a JPEG image of 480 x 320 pixels

#### Scenario: A small image
- **WHEN** a driver loads a PNG image of 200 x 200 pixels
- **THEN** the artwork has exactly the bytes of that image

#### Scenario: WebP with transparency
- **WHEN** a driver loads a WebP image with transparent pixels
- **THEN** the artwork is a PNG image

### Requirement: The preferred sizes come from the library
A driver SHALL be able to ask for the preferred sizes of the normal, small, medium and large image. The
normal and large size SHALL be 480 x 480, the medium size 100 x 100 and the small size 60 x 60 pixels.

#### Scenario: A device that scales by itself
- **WHEN** a driver asks for the preferred sizes to request an image from its device
- **THEN** the size of the normal image is 480 x 480

### Requirement: Loading is limited
A download, with the wait for others, SHALL end with an error after 10 seconds, when the answer is over 8 MiB, or after 5
redirects. An image with a side over 4096 pixels, or that needs over 64 MiB to decode, SHALL be refused
with an error before it is decoded. Decoding and scaling SHALL NOT hold up the other tasks of the
driver.

#### Scenario: An endless answer
- **WHEN** a server keeps sending data for an image
- **THEN** loading ends with an error after 8 MiB, or after 10 seconds if that is earlier

#### Scenario: An image with huge dimensions
- **WHEN** a driver loads a small file that claims to be an image of 50000 x 50000 pixels
- **THEN** loading ends with an error and no memory for its pixels is taken

### Requirement: Certificates are checked unless the driver says otherwise
A download over https SHALL fail when the certificate of the server is not valid, unless the driver
accepts invalid certificates for that request. Accepting them for one request SHALL NOT affect others.

#### Scenario: A device with a self-signed certificate
- **WHEN** a driver accepts invalid certificates for a request to a device with a self-signed certificate
- **THEN** the image is downloaded, and another request to that device without the setting fails

### Requirement: Headers stay with their server
Headers the driver sets for a download SHALL be sent to the host and port of the URL only. A redirect
of such a request to another host or port, or from https to http, SHALL be followed without them.

#### Scenario: A redirect to another host
- **WHEN** a request with a token header is redirected to another host
- **THEN** the other host receives the request without the token header

### Requirement: Only files of the library are touched
In the directory of the cache, the driver SHALL only count and remove files it named itself.

#### Scenario: A directory with images of the driver
- **WHEN** the directory of the cache also has a `default-cover.png` of the driver and all artwork is removed
- **THEN** `default-cover.png` is still there

### Requirement: Loaded artwork is cached
The driver SHALL keep loaded artwork in its data directory. Loading the same source again SHALL use the
kept image without a download, also after a restart. Sources are the same when they have the same key:
the one the driver gave, or else the URL or the bytes. Several loads of the same source at a time SHALL
download it once.

#### Scenario: The same cover again
- **WHEN** a driver loads a URL, restarts and loads the URL again
- **THEN** the server receives one request

#### Scenario: A URL whose image changes
- **WHEN** a driver loads the same URL first with the key `track-1` and then with the key `track-2`
- **THEN** the image is downloaded twice and the two artworks are different

### Requirement: The cache has a maximum size
The images on disk SHALL take at most the configured size, 100 MB by default. The driver SHALL make room
before it writes an image, removing those first that were not used for the longest time. One that is in
use or cannot be removed SHALL be skipped and the next one tried. With the size 0, or when the directory
cannot be written, the driver SHALL keep at most 8 MiB of images in memory and nothing on disk; the
latter SHALL be logged once as a warning.

#### Scenario: The cache is full
- **WHEN** a new image would exceed the maximum size
- **THEN** the images unused for the longest time are removed until it fits, and then it is written

#### Scenario: The oldest image cannot be removed
- **WHEN** room is needed and the image unused for the longest time is in use
- **THEN** it is kept and the next images are removed instead

#### Scenario: A smaller limit after a restart
- **WHEN** a driver with 80 MB of images is restarted with a limit of 20 MB and uses the cache
- **THEN** the images unused for the longest time are removed until at most 20 MB are left

#### Scenario: A read-only directory
- **WHEN** the data directory cannot be written
- **THEN** loading still returns artwork that a Remote can show

### Requirement: An image that does not fit is not written
When not enough room can be made, or the disk or a quota is full, the driver SHALL NOT keep the image in
the cache, and SHALL log a warning. Loading SHALL still return artwork, which is sent as a base64 data
URI. Deferred artwork SHALL be answered with the loaded image without keeping it.

#### Scenario: Only images in use are left
- **WHEN** the limit is reached and every cached image is in use
- **THEN** a new image is not written, a warning is logged, and the player's `media_image_url` is a base64 data URI

#### Scenario: A quota of the file system
- **WHEN** the file system refuses to write an image because a quota is reached
- **THEN** other images are removed and writing is tried once more, and after that the image is sent as a base64 data URI

#### Scenario: A thumbnail that does not fit
- **WHEN** a Remote requests deferred artwork and there is no room for the image
- **THEN** it receives the image, and the next request loads it again

### Requirement: Artwork in use stays available
While an entity reports artwork, the driver SHALL NOT remove its image to make room, on disk or in
memory, and SHALL NOT forget its source. This does not apply to the thumbnails of media items.

#### Scenario: A long pause
- **WHEN** a player reports artwork loaded from bytes and the cache is then filled with 5000 thumbnails
- **THEN** a Remote that requests the URL of the player's artwork receives the image

#### Scenario: The next track
- **WHEN** the player reports other artwork
- **THEN** the image of the previous one can be removed to make room

### Requirement: Artwork can be kept apart by scope
A driver SHALL be able to load artwork in a named scope, such as one per device. The same key in two
scopes SHALL be two artworks, also after a restart.

#### Scenario: The same key on two devices
- **WHEN** a driver loads different bytes with the key `track-1` in the scopes `device-1` and `device-2`
- **THEN** a Remote gets a different image for each

### Requirement: Artwork can be removed
A driver SHALL be able to remove all images of a scope, or all images, also those loaded before a
restart and those an entity still reports. Loads that are running there SHALL end without keeping an
image, and remembered sources and failures SHALL be forgotten. Other scopes SHALL NOT be affected.

#### Scenario: The user removes a device
- **WHEN** a driver restarts and removes the images of the scope `device-1`
- **THEN** no image of `device-1` is left on disk and those of `device-2` are still served

### Requirement: Cached artwork can be looked up
A driver SHALL be able to get the artwork of a key that is in the cache, without the image or its
source. The lookup SHALL NOT download anything, and SHALL return nothing when the image is not cached.

#### Scenario: An item shown before
- **WHEN** a driver loaded bytes with the key `track-1` and looks up `track-1` when the item plays again
- **THEN** it gets the artwork and can report it in one update with the title

#### Scenario: A new item
- **WHEN** a driver looks up a key it never loaded
- **THEN** it gets nothing

### Requirement: A failed source is not requested again at once
After a source failed to load, loading it again within 60 seconds SHALL return the same error without a
request to the server, unless it has other headers or another choice about certificates. A download that
only waited for others SHALL NOT count as a failure of its source.

#### Scenario: A new token
- **WHEN** a request is answered with 401 and the driver loads the same URL with another token at once
- **THEN** the server receives the second request

#### Scenario: A missing cover
- **WHEN** a URL answers with 404 and the driver loads it again 10 seconds later
- **THEN** it gets the same error and the server receives no second request

### Requirement: A source can have fallbacks
A driver SHALL be able to name further sources for an artwork. They SHALL be tried in order, and the
first one that loads SHALL be used. When none loads, the error SHALL be the one of the last source.

#### Scenario: The cover is missing
- **WHEN** a driver loads a cover URL that answers with 404, with the bytes of a bundled icon as fallback
- **THEN** it gets the artwork of the icon

### Requirement: The artwork of a player follows the latest source
A driver SHALL be able to show a source as the artwork of a media player without waiting for it. Once
loaded, the artwork SHALL be reported for the player, unless another source was shown or the artwork
was cleared meanwhile. Showing the source that is shown or being loaded SHALL NOT load it again, and
SHALL bring the image back if the driver cleared it in another way. A source that failed SHALL be loaded
again when it is shown later.

#### Scenario: A quick track change
- **WHEN** a driver shows a slow URL and then a fast one
- **THEN** the player gets the image of the second URL only

#### Scenario: The same track after a stop
- **WHEN** a driver shows a source, clears the media of the player in an update and shows the source again
- **THEN** the player has the image again

#### Scenario: Cleared while loading
- **WHEN** a driver shows a URL and clears the artwork before it is loaded
- **THEN** the image attributes of the player are `null` and stay so

### Requirement: An outdated image does not stay
The previous image of the player SHALL be cleared when none of the sources shown since is loaded within
1 second of the first of them, or when one fails. The artwork SHALL still be reported if it loads later. A failure SHALL be logged as a warning.

#### Scenario: The user skips quickly
- **WHEN** a player has an image and the driver shows a new slow source every 0.8 seconds
- **THEN** the image is cleared about 1 second after the first of them

#### Scenario: The new cover is missing
- **WHEN** a driver shows a URL that answers with 404 while the player has the image of the previous track
- **THEN** the image attributes of the player become `null`

### Requirement: Artwork can be loaded when a Remote asks for it
A driver SHALL be able to get artwork for a source without loading it, and report it at once. The
source SHALL be loaded when a Remote requests the image. The driver SHALL remember the 1000 most
recently used sources, with at most 16 MiB of image bytes, and those of artwork in use.

#### Scenario: A page of albums
- **WHEN** a media browser returns 50 items with deferred artwork
- **THEN** the Remote gets its answer without any download, and a thumbnail is downloaded when the Remote requests it

### Requirement: Image functions can be used on their own
A driver SHALL be able to download an image without scaling or caching it, to read its format and
dimensions, to scale it to a size, and to get it as base64 text or as a data URI with the type of its
actual format.

#### Scenario: A driver that processes the image
- **WHEN** a driver downloads a PNG image, scales it to 100 x 100 and takes it as a data URI
- **THEN** the text starts with `data:image/png;base64,`

### Requirement: A server-relative image path can be completed
A driver SHALL be able to complete an image address with the base URL of its server. An absolute http
or https URL SHALL be returned unchanged, a path SHALL get the scheme, host and port of the base, and
anything else, such as a path that leads to another host, SHALL give nothing.

#### Scenario: A path of the server
- **WHEN** a driver completes `/api/image/1?size=l` with the base `http://192.0.2.5:8123/base`
- **THEN** it gets `http://192.0.2.5:8123/api/image/1?size=l`

#### Scenario: An absolute URL
- **WHEN** a driver completes `https://images.example/1.jpg` with any base
- **THEN** it gets `https://images.example/1.jpg`

### Requirement: Secrets of artwork sources are not logged
Log output and error texts SHALL contain no user information, query or header of a source URL or
request, and no image data.

#### Scenario: A token in the URL
- **WHEN** loading `http://user:pw@host/cover.jpg?token=abc` fails
- **THEN** the error and the log name `http://host/cover.jpg` only
