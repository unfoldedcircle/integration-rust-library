# Porting a driver to ucr-integration

This page is for people who move a driver from the Python or Node.js library, or from their own Rust code, to
`ucr-integration`. Many things a driver did there are done by the library here, and some are done differently on
purpose. Each section says what a driver did, what to do instead, and why.

To start, generate a new driver from the [template](https://github.com/unfoldedcircle/integration-rust-sdk/tree/main/template) (see the [quick start](quick-start.md#a-driver-of-your-own)), then move the code of the old
driver into it. The types named here are documented in the crate (`cargo doc --open`); the
[examples](https://github.com/unfoldedcircle/integration-rust-sdk/tree/main/crates/ucr-integration/examples) are drivers that can be run.

## Entity state: report it once

**Before:** the driver sent `entity_change` itself, and sent the state again when a Remote subscribed, woke up or
asked for it.

**Now:** report a change once with `EntityHandle::update`. The library keeps the attributes of every entity and
delivers them:

- only what changed, to the Remotes that subscribed to the entity and are not in standby;
- the current state, when a Remote subscribes to an entity after it read the entity states (before that, the answer
  to `get_entity_states` brings it);
- what a Remote missed during standby, when it wakes up;
- the answer to `get_entity_states`, without asking the driver.

There is no handler for `subscribe_events`, standby or `get_entity_states`. An update with the value an entity has
already is not sent ([ADR 0005](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/docs/adr/0005-one-entity-registry-the-library-owns-entity-state.md)).

## Remote events: ask whether the device is wanted

**Before:** the driver handled `connect`, `disconnect`, `enter_standby` and `exit_standby`, and connected to its
device or disconnected from it there.

**Now:** a device that a Remote uses is *wanted*. Group the entities of a device with `IntegrationHandle::add_device`,
then:

- `DeviceHandle::wanted` tells whether an awake Remote uses one of its entities. Connect while it is wanted,
  disconnect when it is not;
- `Wanted::woken` tells that a Remote starts to use the device, to refresh a connection that may have gone stale: it
  woke up from standby, asked to connect again, or subscribed to the first entity of the device. Keep the work on each
  `woken` short, since it comes more often than only after standby;
- `Supervisor` does both for you, with a backoff between failed attempts.

See the examples [device](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/crates/ucr-integration/examples/device.rs) and
[supervisor](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/crates/ucr-integration/examples/supervisor.rs).

## Device state: the driver's, not a device's

**Before:** the driver set `device_state` from the connection to its device: `CONNECTING`, `CONNECTED`, `ERROR`.

**Now:** the device state is that of the driver as a whole. It is `Connected` from the start, and changes only with
`IntegrationHandle::set_device_state`. Set `Error` or `Disconnected` only when the driver cannot work at all: a Remote
may stop talking to it. The connection of a device goes to `DeviceHandle::set_connection` instead: while a device is
unreachable, and while it connects again after that, its entities show as unavailable
([ADR 0010](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/docs/adr/0010-the-device-state-is-the-drivers-not-a-devices.md)).

`Connecting` is optional, and it keeps the states of the entities when the device was connected or disconnected
before: entities don't show as unavailable each time a Remote wakes up or subscribes. `Supervisor` always reports
`Connecting`, and `Unreachable` when an attempt fails. An entity can still report `Unavailable` as its own state,
while its device is connected.

## Media position: report jumps, not seconds

**Before:** the driver sent the media position every second, or counted on and filtered what it sent.

**Now:** the position is a snapshot, valid at the time it was read. While the state is playing, the Remote counts on
from that time by itself, also when it gets the snapshot late: after a wake from standby, a reconnect, or when its
user interface starts in the middle of a track. The library sends the position and its time as reported; it never
changes them.

- Send a new position whenever it no longer follows from the last one: when playback starts, pauses or resumes, after
  a seek, fast forward or rewind, when a new media item starts (also at 0 again), and when buffering ends. Send the
  state in the same update if it changed too.
- While playback goes on, a position every 10 to 60 seconds corrects drift. More often only costs energy.
- Give the time the position was read with `position_at(seconds, SystemTime)`, or `position_updated_at` with an
  RFC 3339 time in UTC. It is on the clock of the driver's host: convert a time the device reports on its own clock,
  for example the current time minus the age of the position, and don't forward it.
- Change the time only when the position was read again, not when the volume or another attribute changes.
- Leave the time out when it is not known; don't estimate it. A new position without a time gets the time the library
  received it.
- Keep the clock of the driver's host in sync, for example with NTP. From Integration API 0.21.1 on, the Remote
  corrects a constant difference to the clock of a driver on another host, but a clock that jumps makes the shown
  position jump.

## Long commands: answer, then keep sending

**Before:** a command handler sent a long sequence or many repetitions, and answered when it was done.

**Now:** the commands of a device run one at a time, in order, and each has a deadline of 10 seconds by default
(`IntegrationBuilder::command_timeout`), counted from its arrival. A command that takes longer holds up the next one,
and is answered as timed out; a command whose time ran out while it waited is not run. Start the sending in a task of
its own, answer `Ok` at once, and let the next command stop it between two sends. The example
[long_command](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/crates/ucr-integration/examples/long_command.rs) shows how.

## Images: a URL the Remote can fetch

**Before:** the driver served images on its WebSocket port, with a plain HTTP request.

**Now:** the library serves only WebSocket on its port. Give `MediaPlayerUpdate::image_url` a URL of the device, or a
data URI with a base64 image for a small one. A driver that needs to serve images opens its own listener: the
Integration API asks for ports above 10000 for a second server socket, and a listener on port 0 gets a free one.

## Strict input, with a reason

**Before:** the driver took what came, and guessed.

**Now:** the library checks the messages of a Remote before they reach the driver. A command with a parameter of the
wrong type or out of its range is answered with an error, and the handler is not called. A whole number sent as a
float, such as `5.0`, is taken. The library is tolerant where a newer Remote may send more: fields and values it does
not know are ignored.

An environment variable with an invalid value, such as `UC_INTEGRATION_HTTP_PORT=abc`, stops the driver at start with
`Error::InvalidEnvironment` rather than run with a port nobody chose.

## What the library brings

Don't carry these over from the old driver:

| The old driver had | Use instead |
|---|---|
| Its own mDNS daemon, to find devices | `IntegrationHandle::discovery` ([ADR 0008](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/docs/adr/0008-discovery-and-advertisement-go-through-providers.md)) |
| Its own JSON configuration file | `config::ConfigStore`, or `config::DeviceStore` for a list of devices |
| A setup with a menu to add, change and remove devices, and to back them up | `setup::DeviceSetupFlow` with a `setup::DeviceSetup`: the driver writes how a device is found (`discover`) and paired (`pair`); see the [setup guide](setup/index.md) |
| Settings pages after pairing, a page before the search or a field on the choice page, its own menu entries | `DeviceSetup::SETTINGS_PAGES` with `settings_form` and `apply_settings`; `DeviceSetup::search_form` and `DeviceSetupFlow::choice_field`; `DeviceSetup::menu_actions` and `action` |
| An address field or an expert mode on its first setup page | the advanced setup of the standard flow: the checkbox `uc.expert` on the intro page in `driver.json`, see [The pages of a setup](setup/pages.md) |
| A page that waits for a button press on the device, with a loop that polls | `SetupUi::wait_for` in the standard flow, `SetupContext::wait_for` in an own flow |
| Its own log setup for the systemd journal | `logging::init` |
| A debug option in its setup | `DeviceSetupFlow::with_log_level`, or `LogHandle::override_field` with `override_from_field` in an own flow; `LogHandle::with_driver_targets` for debug of the driver only |
| A test client that plays the Remote | `RemoteSimulator` of the crate `ucr-integration-testing`, see [Testing a driver](testing.md) |

## Panics

A panic in a command handler, a setup flow, a voice handler or a media browser is caught: the Remote gets an error,
and the driver goes on. This needs unwinding: with `panic = "abort"` in the driver's profile, a panic ends the
driver.

## Driver version

`driver_version` sends the English name of the driver as `name`, and the version of the Integration API the library
implements as `api` (`INTEGRATION_API_VERSION`). That is not the version of the `uc_api` crate.

The version of the driver may have up to 40 characters, so a local build can use a version from `git describe`, such
as `0.0.4-pre04-31-g7e804a1-dirty`. A longer one stops the driver at `bind`. The `driver.json` of an install archive
allows only 20 characters: a driver with a longer version logs a warning at `bind`, and the template's `package.sh`
refuses to pack it.
