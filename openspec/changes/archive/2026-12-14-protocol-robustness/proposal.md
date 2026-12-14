# Proposal

## Why

Points of issue #31:

- **No limit on connections.** A driver usually has one connection per Remote. A client in the
  network could open connections until the process runs out of file descriptors, and each
  handshake may take 10 seconds. Dozens of connections mean that something is wrong; refusing
  them protects the connections that work, instead of making the situation worse.
- **A voice frame did not reset the count of malformed messages**, although the spec says that a
  well-formed message resets it.
- **The redaction tests left secrets out.** They planted a secret under some of the secret keys
  only: `access_token`, `refresh_token`, `pin`, `client_secret`, `header_value` and the `text` and
  `textarea` fields of a setup page were not tested. Since #77 a backup page shows the credentials
  of all devices in a `textarea`. Two properties tested little: random text is almost never JSON,
  and one property held by construction.
- **The avahi parser had no test with random input**, although its input comes from any device in
  the network and it indexes bytes by hand.

## What Changes

- `IntegrationBuilder::max_connections`, 10 by default: connections over the limit, handshakes
  included, are closed at once, with one warning while connections are refused.
- A voice frame resets the count of malformed messages.
- Property tests: every secret key and setup field with its own list in the test, a check that
  every value under a secret key is hidden, text made from cut or changed JSON; avahi lines
  without a panic.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `websocket-server`: a limit on open connections.
- `message-handling`: a voice frame resets the count of malformed messages.

## Impact

- Public API: `IntegrationBuilder::max_connections`. No new crates.
- CI: the new property tests take well under a second.
