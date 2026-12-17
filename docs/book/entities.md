# Entities

An entity is what a driver offers to the Remote: a switch, a light, a media player. The user configures entities in
the Remote, and the Remote sends them commands. The driver defines each entity, adds it with the code that executes
its commands, and reports its attributes whenever the device reports them.

The types are in the module `ucr_integration::entity`.

## Defining an entity

An entity is an `Entity<K>`, where `K` is its kind, such as `Switch` or `Light`. Each kind has a constructor that
takes the id and the name:

```rust
use ucr_integration::entity::{Switch, SwitchFeature, SwitchState};

let lamp = Switch::entity("switch.desk", "Desk lamp")
    .with_features([SwitchFeature::OnOff, SwitchFeature::Toggle])
    .with_area("Office")
    .with_attributes(SwitchState::Off);
assert_eq!(lamp.id(), "switch.desk");
```

The id must not change: the Remote stores it for every entity the user configured. The name is a `Text`, so a plain
string is the English name, and `Text::en("Temperature").with("de", "Temperatur")` adds translations.

Every kind has these methods:

| Method | Sets |
| --- | --- |
| `with_icon(icon)` | the icon, for example `uc:light`; without one the Remote uses the icon of the entity type |
| `with_description(text)` | a description for the user |
| `with_area(area)` | the area the entity is in, for example `Living room` |
| `with_attributes(update)` | the attributes the entity has from the start; without them it has no state until its first update |

The other methods depend on the kind. Most kinds have `with_features`, which replaces the features set before, and
many have `with_device_class`. The constructor sets the features every entity of the kind has: `Switch::entity` sets
`SwitchFeature::OnOff`, `Button::entity` the press feature, `IrEmitter::entity` the IR send feature. A `Webview`
takes its URL in the constructor: `Webview::entity(id, name, url)`.

A sensor, for example:

```rust
let outside = Sensor::entity("sensor.outside", "Outside temperature")
    .with_device_class(SensorDeviceClass::Temperature)
    .with_decimals(1)
    .with_attributes(SensorUpdate::new().state(SensorState::On).value(21.5));
```

A `Remote` entity can also propose a button mapping and pages of on-screen buttons, with `with_button_mapping` and
`with_user_interface`. The types are in `entity::ui`; its crate documentation has an example.

## Adding it to the driver

`IntegrationHandle::add_entity` adds an entity with its command handler, and returns an `EntityHandle<K>`. From the
example [`switch`](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/crates/ucr-integration/examples/switch.rs):

```rust
let lamp = handle
    .add_entity(
        Switch::entity("switch.lamp", "Lamp")
            .with_features([SwitchFeature::OnOff])
            .with_attributes(SwitchState::Off),
        |lamp: EntityHandle<Switch>, command: SwitchCommand| async move {
            let state = match command {
                SwitchCommand::On => SwitchState::On,
                SwitchCommand::Off => SwitchState::Off,
                _ => return Err(CommandError::NotImplemented("only on and off".into())),
            };
            info!(?state, "the lamp was switched");
            lamp.update(state).await.ok();
            Ok(())
        },
    )
    .await?;
```

An entity can be added at any time, also before the first Remote connects. Remotes that are connected and support it
are told about the new entity. The add checks the definition: it fails with `Error::InvalidEntity` for an empty id or
a definition the kind cannot use, and with `Error::DuplicateEntity` for an id that exists already.

The entities that depend on one connection belong to a device. `IntegrationHandle::add_device` returns a
`DeviceHandle`, and its `add_entity` works the same way. From the example
[`device`](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/crates/ucr-integration/examples/device.rs):

```rust
let strip = handle.add_device("power-strip").await?;
for (id, name) in [
    ("switch.outlet-1", "Outlet 1"),
    ("switch.outlet-2", "Outlet 2"),
] {
    let outlet = Switch::entity(id, name).with_attributes(SwitchState::Off);
    let handler = switch as fn(EntityHandle<Switch>, SwitchCommand) -> _;
    strip.add_entity(outlet, handler).await?;
}
```

While the device is unreachable, its entities show as unavailable. [Devices and their connections](devices.md) explains
the rest.

Both handles have the same three methods:

| Method | Adds |
| --- | --- |
| `add_entity(entity, handler)` | an entity of any kind, with a `CommandHandler` |
| `add_media_player(entity, handler)` | a media player whose handler is also its `MediaBrowser`, see the example [`media_browse`](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/crates/ucr-integration/examples/media_browse.rs) |
| `add_voice_assistant(entity, handler)` | a voice assistant, with a `VoiceHandler`, see the example [`voice`](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/crates/ucr-integration/examples/voice.rs) |

`EntityHandle` is cheap to clone and can be used from any task. Dropping it does not remove the entity.

## Updating attributes

`EntityHandle::update` reports attributes of the entity. Each kind has an update builder, such as `SwitchUpdate` or
`MediaPlayerUpdate`, where only what is set is reported. Every kind with a state, except `Climate` and `Raw`, also
takes the state itself as an update:

```rust
let update = SwitchUpdate::new().state(SwitchState::On);
let same: SwitchUpdate = SwitchState::On.into();
assert_eq!(update, same);
```

Call `update` whenever the device says something, whether or not a Remote is connected. The library does the rest:

- it keeps the latest value of every attribute;
- it sends only the attributes whose value changed; an update with the values the entity has already sends nothing;
- it sends them to the Remotes that subscribed to the entity, and that know its entity type;
- a Remote in standby gets the current attributes of the changed entities when it wakes up;
- it answers `get_entity_states` from what it keeps, without asking the driver.

`update` fails only with `Error::Stopped`, when the driver is not running anymore. An update of an entity that was
removed is ignored.

Report what the device confirms, not what was commanded: the Remote shows what the entity reports.

The position of a media player has rules of its own: see the documentation of `MediaPlayerUpdate::position` and
[Media position](porting.md#media-position-report-jumps-not-seconds) in the porting guide.

## Commands

### The handler

A `CommandHandler<K>` executes the commands of an entity of kind `K`. It gets the handle of the entity and a typed
command, such as `SwitchCommand` or `LightCommand`. The library parses the command before the handler runs. An unknown
command id is answered as not implemented (501), and a parameter of the wrong type or outside its range as a bad
request (400): the handler is not called. A media player is the exception for an unknown id: it gets it as
`MediaPlayerCommand::Simple`, for the simple commands it defines, see [Media players](media-players.md).

A struct that implements the trait:

```rust
use ucr_integration::entity::{CommandError, CommandHandler, EntityHandle, Switch, SwitchCommand, SwitchState};

struct Relay { /* the connection to the device */ }

impl CommandHandler<Switch> for Relay {
    async fn command(&self, entity: &EntityHandle<Switch>, command: SwitchCommand) -> Result<(), CommandError> {
        let on = match command {
            SwitchCommand::On => true,
            SwitchCommand::Off => false,
            _ => return Err(CommandError::NotImplemented("only on and off".into())),
        };
        // Send it to the device here, and fail with `CommandError::ServiceUnavailable` if
        // the device cannot be reached.
        let state = if on { SwitchState::On } else { SwitchState::Off };
        entity.update(state).await.ok();
        Ok(())
    }
}
```

A function or a closure that takes the handle by value and the command is a handler too. The example `device` uses a
function:

```rust
async fn switch(outlet: EntityHandle<Switch>, command: SwitchCommand) -> Result<(), CommandError> {
    let state = match command {
        SwitchCommand::On => SwitchState::On,
        SwitchCommand::Off => SwitchState::Off,
        _ => return Err(CommandError::NotImplemented("only on and off".into())),
    };
    info!(outlet = outlet.id(), ?state, "switched");
    outlet.update(state).await.ok();
    Ok(())
}
```

A closure can hold the handles of other entities. In the example `switch`, a button turns the lamp off:

```rust
handle
    .add_entity(
        Button::entity("button.all-off", "All off"),
        move |_button: EntityHandle<Button>, _command: ButtonCommand| {
            let lamp = lamp.clone();
            async move {
                lamp.update(SwitchState::Off).await.ok();
                Ok(())
            }
        },
    )
    .await?;
```

A kind without commands, such as `Sensor` or `Webview`, is added with `NoCommands` as its handler:
`handle.add_entity(outside, NoCommands).await?`.

### Errors

`Ok` tells the Remote that the command was accepted. A `CommandError` is sent to the Remote with its status code and
text:

| Variant | Status | For |
| --- | --- | --- |
| `BadRequest(text)` | 400 | the command or one of its parameters is not valid |
| `NotFound(text)` | 404 | what the command refers to does not exist |
| `Timeout` | 408 | the device did not answer in time |
| `Conflict(text)` | 409 | the command conflicts with one that is running |
| `NotImplemented(text)` | 501 | the entity does not support the command |
| `ServiceUnavailable(text)` | 503 | the device cannot be reached at the moment |
| `Failed(text)` | 500 | the command failed for another reason |

A panic in a handler is caught: the Remote gets a 500, and the next command runs. This needs unwinding; with
`panic = "abort"` the driver ends instead.

### Order and timeout

The commands of an entity run one at a time, in the order they arrived, on a task of their own. The entities of one
device share that task, so their commands wait for each other. An entity without a device has a task of its own.

A command has the command timeout from its arrival, the time it waits behind other commands included. The default is
10 seconds; `IntegrationBuilder::command_timeout` changes it, and it must be more than 0. A handler that is not done by
then is dropped, and a command whose time ran out while it waited is not run. The Remote gets `Timeout` (408) in both
cases.

So return as soon as the device took the command. For longer work, such as a send that repeats while a button is
held, start a task, return `Ok`, and let the next command stop it. The example
[`long_command`](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/crates/ucr-integration/examples/long_command.rs)
shows how. Don't block the thread in a handler: use asynchronous I/O or `tokio::task::spawn_blocking`.

### Press and hold

A `Remote` entity made with `with_press_and_hold()` gets a held button as one `RemoteCommand::Hold` and one
`RemoteCommand::Release`, instead of a stream of `Send`s with a repeat count. It has the feature `stop_send`, which
makes the Remote send the messages of press-and-hold; the Integration API documents them as a draft.

| What the user does | What the handler gets |
| --- | --- |
| Taps the button | `Send { command, .. }` |
| Holds it, from the first auto-repeat on, about 600 ms after the press | `Hold { command }`, once; the library answers the repeated requests itself |
| Releases the held button | `Release { command, reason: ReleaseReason::Released }` |
| Releases it while nothing is held | `Stop { command: None }`: end what the driver still runs, such as the repeats of a `Send` |

A held button gets no `Send` before its `Hold`: the Remote sends a tap only at the release of a button that was not
held, as it does for IR. On-screen buttons already work this way. A physical button still sends a tap at the press,
before the hold, until [remote-ui#127](https://github.com/unfoldedcircle/remote-ui/issues/127) is fixed; a long press
of OK then opens the app before the long press arrives.

A hold also ends, with its reason, when no request of the button came for 300 ms (`KeepAliveTimeout`), when the Remote
disconnects or goes to standby (`RemoteGone`), when another command arrives for an entity of the same device
(`Replaced`), when the entity is removed (`Removed`), and when the driver stops (`Shutdown`; the driver waits up to a
second for it).

The library keeps the order of the commands of a device: a hold owns the task of its device until its release, so
nothing runs between a `Hold` and its `Release`.

- Every `Hold` your handler was called with is followed by exactly one `Release`, before any other command of the
  device, also when the `Hold` returned an error.
- A `Hold` that waited behind other commands while the user released the button is not passed on, and no `Release`
  follows: the device was never told to hold the key.
- Start the long press in `Hold` and return. The `Release` waits for the handler, up to the command timeout.
- Answer `Stop` with `Ok`, also when nothing runs.

```rust
let remote = Remote::entity("remote.tv", "TV")
    .with_simple_commands(["VOLUME_UP", "VOLUME_DOWN"])
    .with_press_and_hold();

// In the handler:
match command {
    RemoteCommand::Hold { command, .. } => tv.start_long_press(&command).await?,
    RemoteCommand::Release { command, .. } => tv.end_long_press(&command).await?,
    RemoteCommand::Stop { .. } => repeats.cancel(),
    // ...
}
```

The example `long_command` sends a held command until its release.

## Changing entities at runtime

| Method | What it does |
| --- | --- |
| `EntityHandle::redefine(entity)` | replaces the definition, for example after the device got new features; the attributes and the subscriptions stay |
| `EntityHandle::remove()` | removes the entity; removing it again does nothing |
| `DeviceHandle::remove()` | removes the device and all its entities |

Remotes that support it are told. Others see a new definition when they request the available entities again.

`redefine` takes an entity with the same id, or fails with `Error::InvalidEntity`; attributes set on it are not
applied. After `remove`, a command that is running finishes, and the commands waiting behind it are answered as not
found. An entity the user configured stays configured in the Remote and is shown as unavailable.

A handle belongs to the one entity it was returned for. After a remove, `redefine` fails with `Error::UnknownEntity`
and `update` is ignored, also when an entity with the same id was added since.

The example [`devices`](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/crates/ucr-integration/examples/devices.rs)
follows the stored devices. A new name redefines the entity, a new address starts over with a new device:

```rust
DeviceChange::Updated { old, new: lamp } => {
    if old.address == lamp.address {
        // The name or the fade time changed: the connection stays, the entity gets
        // the name.
        if let Some(running) = devices.get(&lamp.id) {
            running.switch.redefine(entity(&lamp)).await?;
        }
        continue;
    }
    // A new address: start over with it. The connection function of the
    // supervisor holds the old one.
    if let Some(running) = devices.remove(&lamp.id) {
        running.device.remove().await?;
    }
    devices.insert(lamp.id.clone(), add(&handle, lamp).await?);
}
```

## Kinds the library has no type for

`Raw` is an entity of any type, with features, attributes and commands as they are on the wire. Use it for an entity
type the library has no kind for yet. The names and values are the ones of the
[entity documentation](https://github.com/unfoldedcircle/core-api/tree/main/doc/entities); the library does not
check them.

```rust
use ucr_integration::entity::{Raw, RawUpdate};

let sensor = Raw::entity("sensor", "sensor.outside", "Outside temperature")
    .with_device_class("temperature")
    .with_option("decimals", 1)
    .with_attributes(RawUpdate::new().set("state", "ON").set("value", 21.5));
```

`Entity<Raw>` has `with_features`, `with_device_class` and `with_option`, all with strings. `RawUpdate::set` sets an
attribute by name. The handler gets a `RawCommand` with the fields `cmd_id` and `params`. From
[`tests/devices.rs`](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/crates/ucr-integration/tests/devices.rs):

```rust
impl CommandHandler<Raw> for Recorder {
    async fn command(
        &self,
        entity: &EntityHandle<Raw>,
        command: RawCommand,
    ) -> Result<(), CommandError> {
        let name = format!("{} {}", entity.id(), command.cmd_id);
        self.log.lock().unwrap().push(format!("start {name}"));
        if command.cmd_id == "wait" {
            self.release.notified().await;
        } else {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        self.log.lock().unwrap().push(format!("end {name}"));
        Ok(())
    }
}
```

The library offers an entity only to Remotes that know its entity type. A Remote that does not say which types it
knows is offered every entity.

## The kinds

| Kind | Constructor | Command | Update |
| --- | --- | --- | --- |
| `Button` | `Button::entity(id, name)` | `ButtonCommand` | `ButtonUpdate` |
| `Climate` | `Climate::entity(id, name)` | `ClimateCommand` | `ClimateUpdate` |
| `Cover` | `Cover::entity(id, name)` | `CoverCommand` | `CoverUpdate` |
| `IrEmitter` | `IrEmitter::entity(id, name)` | `IrEmitterCommand` | `IrEmitterUpdate` |
| `Light` | `Light::entity(id, name)` | `LightCommand` | `LightUpdate` |
| `MediaPlayer` | `MediaPlayer::entity(id, name)` | `MediaPlayerCommand` | `MediaPlayerUpdate` |
| `Number` | `Number::entity(id, name)` | `NumberCommand` | `NumberUpdate` |
| `Remote` | `Remote::entity(id, name)` | `RemoteCommand` | `RemoteUpdate` |
| `Select` | `Select::entity(id, name)` | `SelectCommand` | `SelectUpdate` |
| `Sensor` | `Sensor::entity(id, name)` | none, use `NoCommands` | `SensorUpdate` |
| `Switch` | `Switch::entity(id, name)` | `SwitchCommand` | `SwitchUpdate` |
| `VoiceAssistant` | `VoiceAssistant::entity(id, name)` | none, added with a `VoiceHandler` | `VoiceAssistantUpdate` |
| `Webview` | `Webview::entity(id, name, url)` | none, use `NoCommands` | `WebviewUpdate` |
| `Raw` | `Raw::entity(type, id, name)` | `RawCommand` | `RawUpdate` |

## Testing

A command handler runs in a unit test with `EntityHandle::for_test`, and `Entity::definition()` shows what a
definition sends, see [Testing a driver](testing.md#a-command-handler-and-an-entity-definition).

`RemoteSimulator` of the crate `ucr-integration-testing` plays the Remote: it subscribes, sends commands and returns
the `entity_change` events the driver sends. From
[`tests/entities.rs`](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/crates/ucr-integration/tests/entities.rs),
where `subscribe` is a helper of the test that sends `subscribe_events`:

```rust
let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();
subscribe(&mut remote, &[]).await;

let update = RawUpdate::new().set("state", "ON").set("value", 21);
sensor.update(update).await.unwrap();
let event = remote.expect_event("entity_change").await.unwrap();
assert_eq!(event["msg_data"]["attributes"], json!({ "value": 21 }));
```

[Testing a driver](testing.md) shows how to start the driver for a test and what the simulator can do.
