# Design

## Context

Current State Analysis, measured at commit `cb0a27f` (`feat/entity-registry`):

- `Core` keeps `entities: BTreeMap<String, EntityRecord>` (`engine/core.rs:214-223`); a record is
  a definition and the attributes (`core.rs:194-199`). `publish` (`core.rs:375-394`) sends changed
  attributes to subscribed, awake sessions; `get_entity_states` and the replay after standby read
  `EntityRecord::state` (`core.rs:201-211`).
- The device state is one value set by `Input::SetDeviceState` (`core.rs:299-309`).
- A session has `standby` and `subscriptions`; the Remote's `connect` event only triggers a
  `device_state` event and `disconnect` is ignored (`core.rs:587-616`).
- Commands: `engine::Workers` maps an entity id to the job queue of that entity's worker
  (`engine/mod.rs:86-114`); `entity::worker::run` owns one typed handler and tells removal from
  the closed queue (`entity/worker.rs:34-56`).
- 93 unit tests, 50 end-to-end tests.

The Integration API carries no device id in practice (one device per driver instance), so
nothing of this change is visible on the wire except through `entity_change`, `entity_states`
and `device_state`.

## Goals / Non-Goals

**Goals:**

- A driver states facts about a device (its entities, its connection); the library derives the
  rest.
- No change for entities without a device.

**Non-Goals:**

- Connecting, reconnecting and backoff: the driver's code, later with a helper.
- Rejecting commands for a device that is not connected: a handler may wake a device.

## Decisions

### Public API

```rust
impl IntegrationHandle {
    pub async fn add_device(&self, id: impl Into<String>) -> Result<DeviceHandle, Error>;
}

#[derive(Clone)] pub struct DeviceHandle { /* id, sender to the engine, command lane */ }
impl DeviceHandle {
    pub fn id(&self) -> &str;
    pub async fn add_entity<K: EntityKind>(&self, entity: Entity<K>, handler: impl CommandHandler<K>)
        -> Result<EntityHandle<K>, Error>;
    pub async fn set_connection(&self, connection: DeviceConnection) -> Result<(), Error>;
    pub fn wanted(&self) -> Wanted;
    pub async fn remove(&self) -> Result<(), Error>;
}

#[non_exhaustive] pub enum DeviceConnection { Connected, Connecting, Disconnected, Unreachable }

pub struct Wanted { /* watch receiver */ }
impl Wanted {
    pub fn get(&self) -> bool;
    pub async fn changed(&mut self) -> Result<bool, Error>;          // the new value
    pub async fn wait_for(&mut self, wanted: bool) -> Result<(), Error>;
}
// Error gains: DuplicateDevice(String), UnknownDevice(String)
```

```rust
let bridge = handle.add_device("bridge-1").await?;
let light = bridge.add_entity(Switch::entity("switch.kitchen", "Kitchen"), handler).await?;

let mut wanted = bridge.wanted();
loop {
    wanted.wait_for(true).await?;                                    // a Remote uses the device
    bridge.set_connection(DeviceConnection::Connecting).await?;
    match connect().await {
        Ok(_) => bridge.set_connection(DeviceConnection::Connected).await?,
        Err(_) => bridge.set_connection(DeviceConnection::Unreachable).await?,
    }
    wanted.wait_for(false).await?;                                   // nobody uses it anymore
    bridge.set_connection(DeviceConnection::Disconnected).await?;
}
```

Additive. `Wanted` wraps the watch receiver so that `tokio::sync::watch` is not part of the
public API.

Four connection states and not the three of `device_state` plus "error": the difference
between `Disconnected` (on purpose, entities keep their state) and `Unreachable` (entities
unavailable) is what the existing drivers encode by hand.

### Devices in the core

`Core` gets `devices: BTreeMap<id, DeviceRecord { connection, entities: BTreeSet<id>, wanted }>`
and an `EntityRecord` gets `device: Option<id>`. A device starts `Disconnected`.

**Availability is an overlay, not a write.** The attributes the driver reports are always kept
as they are. What a Remote is sent is the *effective* state: the kept attributes, with `state`
replaced by `UNAVAILABLE` while the entity's device is connecting or unreachable. `publish`,
`get_entity_states` and the replay after standby use the effective state; while the overlay is
on, a reported `state` is kept and not sent. When the overlay goes on or off, one
`entity_change` per entity of the device carries the effective `state` (`UNKNOWN` if none is
kept). Alternative considered: overwriting the entities' state and restoring it from a copy
(what drivers do today; rejected: updates that arrive meanwhile are lost or need a second copy).

**Device state.** After a connection change or a device removal the aggregate is computed and
applied like `Input::SetDeviceState`. `set_device_state` stays for drivers without devices; with
devices the last writer wins.

**Wanted.** A session gets `connected` (true; `disconnect` clears it, `connect` sets it). After
any input that can change it (authentication, disconnect, standby, connect/disconnect events,
subscriptions, entities or devices added or removed) the core recomputes `wanted` for every
device and emits `Effect::Wanted { device, wanted }` where it changed. The engine holds a
`watch::Sender<bool>` per device.

### One command lane per device

`entity::worker` becomes a *lane*: a task with a bounded job queue (32) and a bounded control
queue through which handlers are registered. A handler is stored type-erased (a boxed closure
that parses the command for its kind and calls the typed handler). An entity without a device
gets a lane of its own, as before; the entities of a device share the device's lane, which gives
the ordering per device.

Registering a handler goes from the adding task directly to the lane (awaited, so the driver
code waits if the lane is busy) before the entity is announced to the engine, so that a command
can never find an entity without a handler. Each registration carries a cancellation token that
the engine keeps and cancels when the entity is removed: the lane answers waiting jobs of a
removed entity with 404 and drops the handler. This replaces "the queue was closed" as the sign
of removal, which no longer works for a shared lane.

Alternative considered: one worker per entity plus a lock per device (rejected: a lock does not
give arrival order).

### Bounds

| Bound | Default | When exceeded |
|---|---|---|
| Waiting commands per lane (device, or entity without one) | 32 | the command is answered with 503 |
| Control queue of a lane | 8 registrations | the task that adds an entity waits |

## Risks / Trade-offs

Failure Mode Analysis (dispatch and ordering, standby and reconnect, task lifecycle):

- [A slow entity blocks the others of its device] → by design (ordering); bounded by the command
  deadline. A driver that wants independence adds the entity without a device.
- [The driver never sets a connection] → the device stays `Disconnected`, entities show their
  state: the behaviour without devices.
- [Flapping between connected and unreachable floods Remotes] → one `entity_change` per entity
  and transition, only to subscribed, awake Remotes; standby coalesces. The driver decides when a
  device counts as unreachable.
- [`wanted` flaps when a Remote reconnects] → it does (disconnect, connect, subscribe). A driver
  that wants to keep a connection across that waits before it disconnects; the helper of
  `device-helpers` will have a linger time.
- [A lane outlives its device] → the lane ends when its queues are closed: the engine dropped the
  job senders of all its entities and every `DeviceHandle` is dropped.
- [An entity is added to a removed device] → `Error::UnknownDevice`.
- [A handler registration for an entity that the engine then refuses] → its token is cancelled;
  the lane drops cancelled handlers whenever it registers another.

## Migration Plan

`entity::worker` is rewritten as the lane; `IntegrationHandle::add_entity` keeps its signature
and behaviour. Verification target: unit tests of the core (overlay, aggregate, wanted) and of
the lane; end-to-end tests with the Remote simulator. Default features.

## Open Questions

None.
