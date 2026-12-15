# Introduction

`ucr-integration` is a library for writing integration drivers for the Unfolded Circle Remote Two and Remote 3 in Rust.

An integration driver is a WebSocket server that speaks the
[Integration API](https://github.com/unfoldedcircle/core-api/tree/main/integration-api): the Remote connects to the
driver, sets it up, subscribes to its entities and sends them commands. The library runs that server on
[Tokio](https://tokio.rs) and takes care of the protocol, so that a driver is mostly the code that talks to its devices.

⚠️ The library is under development and not ready for use yet. Its interface can still change.

This book is a cookbook: it shows how to do things with the library, with code from the
[examples](https://github.com/unfoldedcircle/integration-rust-library/tree/main/crates/ucr-integration/examples). The
types are documented in the crate (`cargo doc --open -p ucr-integration`).

- [Quick start](quick-start.md): run an example, read a minimal driver, and start a driver of your own.
- [Entities](entities.md): define entities, report their attributes, and handle their commands.
- [Devices and their connections](devices.md): group entities by device, connect while a Remote uses it, the
  supervisor, and the list of configured devices.
- [Media players](media-players.md): the attributes and commands of a media player, the play position, and browsing
  and searching media.
- [Voice assistants](voice.md): the voice assistant entity and a voice session, from the audio to the response.
- [The setup flow](setup/index.md): how a setup runs on the Remote, the standard flow, the examples and the reference.
- [Porting from Python or Node.js](porting.md): what a driver did there, and what to do instead.
- [Testing a driver](testing.md): test a driver without a Remote and without a device, with a setup script or the
  simulated Remote.
- [Logging and debugging](logging.md): the log output, its levels, the level at runtime, and tracing the messages.
- [Packaging and running a driver](packaging.md): `driver.json`, the archive for the Remote, the environment
  variables, mDNS, TLS and shutdown.

The crates:

- `ucr-integration`: the library for the driver.
- `ucr-integration-testing`: a simulated Remote for testing a driver without a device.

The source is on [GitHub](https://github.com/unfoldedcircle/integration-rust-library).
