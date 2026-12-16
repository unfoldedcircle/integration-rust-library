# ADR 0011 — Artwork is a reference; the library decides how each Remote gets it

|                |                                      |
| -------------- | ------------------------------------ |
| **Status**     | Accepted                             |
| **Supersedes** | — (none)                             |
| **Date**       | 2026-12-16                           |
| **Deciders**   | integration-rust-sdk maintainers     |
| **Related**    | change `media-artwork`; ADR 0002, 0005, 0007 |

## Context

A media player reports its artwork as a URL that the Remote downloads or as a base64 image. A driver
whose images are not at a URL the Remote can open has to serve them, and then needs an address. The
right one depends on the Remote: the loopback address for a driver on the Remote, an address of the
network for one on a server, the mapped port for one in a container. Base64 makes every message large.
The runtime of the Remote is planned to read images from the files of a driver with a special URI.

## Decision

**Artwork the library manages is an opaque reference.** A driver loads an image, gets a reference and
reports it. The public API never shows its URL. The library turns the reference into what a Remote
understands when it sends a message, separately for each Remote.

**The default is a URL on the WebSocket port**, with the host from the connection request of that
Remote, unless the driver or its environment sets another base. The port serves nothing over HTTP but images the driver loaded. Base64 is used only when the
driver chooses it or an image does not fit in the cache, and never for several sizes of an image.

**It is opt-in.** The library does not download, change or replace a URL or an image that a driver sets
itself.

Alternatives considered:

- **A URL the driver asks for.** Rejected: it fixes the form of delivery in every driver, and one URL
  cannot be right for all Remotes.
- **A second port for images.** Rejected: the Remote assigns a driver one port, and a second can be in
  use or not reachable.
- **Base64 by default.** Rejected: large messages, and the same data again for every Remote and state
  request.

## Consequences

**Positive**

- A new form of delivery, such as files read by the runtime, needs no change in drivers.
- No address or port to configure in the usual case, also in a container.

**Negative / costs**

- The listener tells HTTP requests from WebSocket requests, so the transport has one more step.
- The images are readable without the token of the driver by anyone who knows their URL
  and can reach the driver: only the device itself for a driver on the Remote, the network for one on a
  server.
- A driver cannot read the URL, for example to use it elsewhere.
