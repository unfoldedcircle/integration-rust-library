# Design

## Context

Current State Analysis, measured at commit `308d1e7` (`feat/ws-server-core`):

- `engine::Core` (`crates/ucr-integration/src/engine/core.rs:91-98`) holds the metadata, the
  token, the device state and the sessions. A session (`core.rs:60-70`) has the authentication
  and standby flags and what the Remote reported (`RemoteInfo`, `core.rs:52-57`), including
  `supported_entity_types`, which nothing reads yet.
- Every request other than the three driver-information requests is answered with 501
  (`core.rs:258-266`); `exit_standby` sends the device state (`core.rs:320-324`).
- `Effect` has `Send`, `Close` and `StartAuthTimer` (`core.rs:42-49`); the engine task applies
  them and never awaits a Remote (`engine/mod.rs:76-123`).
- `IntegrationHandle` has one method, `set_device_state` (`integration.rs:262-276`).
- 53 unit tests, 29 end-to-end tests.

Constraints: `uc_api::intg::{EntityCommand, EntityChange, AvailableIntgEntity}` have
`entity_type: EntityType`, a closed enum, so a message with an entity type `uc_api` does not know
cannot be parsed or built with them. `entity_available` and `entity_removed` are only understood
by Remotes that list the `webview` entity type.

## Goals / Non-Goals

**Goals:**

- One registry the driver can change at any time; the library owns entity state and delivery.
- Typed definitions, updates and commands per entity kind, with an untyped kind as escape hatch.
- Driver code never runs on the engine task or a connection task.

**Non-Goals:**

- Devices: grouping, availability for all entities of a device, connecting on demand (next change).
- Typed kinds other than switch and button; media browsing.
- Persisting subscriptions: a Remote subscribes again after it reconnects.

## Decisions

### Public API

```rust
pub trait EntityKind: Sealed + Send + Sync + 'static {
    type Command: Send + 'static;   // a parsed command of the kind
    type Update: Send + 'static;    // a partial attribute update of the kind
}

pub struct Entity<K: EntityKind> { /* definition and initial attributes */ }
impl<K: EntityKind> Entity<K> {
    pub fn id(&self) -> &str;
    pub fn with_icon(self, icon: impl Into<String>) -> Self;
    pub fn with_description(self, description: impl Into<Text>) -> Self;
    pub fn with_area(self, area: impl Into<String>) -> Self;
    pub fn with_attributes(self, attributes: impl Into<K::Update>) -> Self;
}

pub struct Switch;
impl Switch { pub fn entity(id: impl Into<String>, name: impl Into<Text>) -> Entity<Switch>; }
impl Entity<Switch> {
    pub fn with_features(self, features: impl IntoIterator<Item = SwitchFeature>) -> Self;
    pub fn with_device_class(self, class: SwitchDeviceClass) -> Self;
    pub fn with_readable(self, readable: bool) -> Self;
}
#[non_exhaustive] pub enum SwitchFeature { OnOff, Toggle }
#[non_exhaustive] pub enum SwitchDeviceClass { Outlet, Switch }
#[non_exhaustive] pub enum SwitchState { On, Off, Unavailable, Unknown }
#[non_exhaustive] pub enum SwitchCommand { On, Off, Toggle }
pub struct SwitchUpdate;            // SwitchUpdate::new().state(SwitchState::On); From<SwitchState>

pub struct Button;                  // Button::entity(id, name); ButtonCommand::Push;
                                    // ButtonUpdate, ButtonState { Available, Unavailable }
pub struct Raw;                     // Raw::entity(entity_type, id, name)
impl Entity<Raw> { with_features(strings); with_device_class(&str); with_option(key, value) }
pub struct RawUpdate;               // RawUpdate::new().set("state", "ON")
pub struct RawCommand { pub cmd_id: String, pub params: serde_json::Map<String, Value> }

pub trait CommandHandler<K: EntityKind>: Send + Sync + 'static {
    fn command(&self, entity: &EntityHandle<K>, command: K::Command)
        -> impl Future<Output = Result<(), CommandError>> + Send;
}
// Also implemented for `Fn(EntityHandle<K>, K::Command) -> impl Future<…>`.

#[non_exhaustive] pub enum CommandError {       // status code of the `result` response
    BadRequest(String),          // 400
    NotFound(String),            // 404
    Timeout,                     // 408
    NotImplemented(String),      // 501
    ServiceUnavailable(String),  // 503
    Failed(String),              // 500
}

#[derive(Clone)] pub struct EntityHandle<K: EntityKind> { /* id, sender to the engine */ }
impl<K: EntityKind> EntityHandle<K> {
    pub fn id(&self) -> &str;
    pub async fn update(&self, update: impl Into<K::Update>) -> Result<(), Error>;
    pub async fn redefine(&self, entity: Entity<K>) -> Result<(), Error>;
    pub async fn remove(&self) -> Result<(), Error>;
}

impl IntegrationHandle {
    pub async fn add_entity<K: EntityKind>(&self, entity: Entity<K>, handler: impl CommandHandler<K>)
        -> Result<EntityHandle<K>, Error>;
}
impl IntegrationBuilder { pub fn command_timeout(self, timeout: Duration) -> Self; }
// Error gains: DuplicateEntity(String), UnknownEntity(String), InvalidEntity(String)
```

```rust
let lamp = handle
    .add_entity(
        Switch::entity("switch.desk", "Desk lamp").with_features([SwitchFeature::OnOff, SwitchFeature::Toggle]),
        |entity: EntityHandle<Switch>, command: SwitchCommand| async move {
            let on = matches!(command, SwitchCommand::On);          // talk to the device here
            entity.update(if on { SwitchState::On } else { SwitchState::Off }).await.ok();
            Ok(())
        },
    )
    .await?;
lamp.update(SwitchState::Off).await?;      // whenever the device reports a change
```

Additive: nothing existing changes. `Error` is non-exhaustive, so new variants do not break.

`EntityKind` is sealed: the wire names of features, attributes and commands come from `uc_api`
and a kind defined outside the library could not be kept in step. `Raw` covers every entity type
without a typed kind. The enums of a kind are the library's own, converted with the `uc_api`
name enums (ADR 0003).

Alternatives considered for the handler: one handler for all entities with a `match` on the
entity type (the existing wrappers; rejected: untyped, and every driver writes the same
dispatch); a stream of commands per entity instead of a handler (rejected for now: the library
could then not enforce the deadline or answer for a driver that forgets to; can be added on top).

### One registry; subscriptions are per-Remote views (ADR 0005)

`Core` gets `entities: BTreeMap<id, EntityRecord { definition, attributes }>`. A session gets
`subscriptions` (all or a set of ids, ids of entities that do not exist included) and, for
standby, `missed_changes` (entity ids) and `missed_definitions` (entity id → type). There is no
second pool: whether a Remote hears about an entity is a property of the session.

An update is always applied to the cache. The changed attributes are computed against the
cache and sent to sessions that subscribed and are awake; for sessions that subscribed and are
in standby the entity id is remembered. On `exit_standby` and nowhere else those are replayed,
with all attributes of the entity; `get_entity_states` clears what it has just delivered.

When a subscribed entity is added with initial attributes, they are sent as `entity_change`:
the Remote subscribed because it has the entity configured and has no state for it.

### Entity definitions on the wire

Local serde types with `entity_type: String` for the definition, `entity_change`,
`entity_states` and `entity_command`, because of the closed `uc_api` enum. `entity_command` is
read leniently: only `entity_id` and `cmd_id` are required, `params` defaults to empty,
`entity_type` and `device_id` are ignored.

### Commands run in a worker task per entity

```
Remote ─entity_command─▶ Core ─Effect::Dispatch─▶ engine task ─try_send(Job)─▶ worker of the entity
                                                                                │ parse → handler (deadline, panic caught)
Remote ◀──result── Core ◀─Input::CommandFinished── engine queue ◀──────────────┘
```

`add_entity` creates a bounded job queue (32) and, once the engine accepted the entity, spawns
the worker that owns the handler and an `EntityHandle`. The engine keeps the queue's sender next
to the links; removing the entity or stopping the engine drops it and the worker ends after the
command it is running. A full queue is answered with 503 by the engine at once. The worker
parses the command (`K`'s parser), runs the handler inside `catch_unwind` and a timeout, and
reports the result through the engine's input queue.

Alternatives considered: calling the handler from the engine or connection task (the Python
wrapper; rejected: one slow device blocks everything, ADR 0002); one task per command (rejected:
no ordering, and the user's volume-up presses must arrive in order). The next change lets the
entities of a device share one worker.

### Bounds

| Bound | Default | When exceeded |
|---|---|---|
| Waiting commands per entity | 32 | the command is answered with 503 |
| Command deadline | 10 s (configurable) | answered with 408, the handler call is dropped |
| Entities, subscriptions per session, missed entities per session | not bounded by a number | bounded by what the driver adds and by the message size limit for subscription requests |

## Risks / Trade-offs

Failure Mode Analysis (message dispatch and ordering, standby and reconnect, task lifecycle):

- [A handler never returns] → deadline; the worker continues with the next command.
- [A handler panics] → caught in the worker; answered with 500; the worker continues.
- [A handler blocks its thread] → it stalls that worker and one runtime thread; documented on
  `CommandHandler`. Not detectable by the library.
- [The Remote disconnects while a command runs] → the handler finishes; the result is dropped
  because the session is gone.
- [An entity is removed while its command waits] → the worker ends after the running command;
  waiting commands are never answered by the worker, so the engine answers them with 404 when it
  drops the queue. Implemented by draining the queue in the engine is not possible (the worker
  owns the receiver), so the worker answers every job it still receives with 404 once the
  entity's handle reports it removed.
- [A Remote subscribes to thousands of ids that never exist] → the set is bounded by the message
  size limit per request and lives only as long as the session.
- [Updates arrive faster than a Remote reads] → events queue in the connection's outbound queue;
  when it is full the connection is closed (ws-server-core), and the Remote resynchronizes with
  `get_entity_states` after it reconnects.
- [A Remote of an older API version gets `entity_available`] → gated on the `webview` marker.
- [An entity type the Remote does not know is listed] → filtered per session once the supported
  types are known; before that everything is listed, as a Remote that never reports them (old
  firmware) knows all types of its time.
- [Order of `entity_change` events differs from the order of updates] → all updates pass the one
  engine queue and each session's outbound queue is FIFO.

Trade-offs:

- A worker task per entity costs a task and a queue per entity; a driver with a thousand entities
  has a thousand idle tasks. Accepted; devices will share workers.
- `update` does not report an unknown entity (it would need an answer from the engine for every
  update). `redefine` does.

## Migration Plan

Nothing to migrate. Verification target: unit tests of `Core` (input → effects), of the wire
types, of each kind's parser and update; end-to-end tests with the Remote simulator for every
scenario that needs a handler or a socket. Built with default features. No test needs a Remote.

## Open Questions

- Should the closed `EntityType` in `uc_api` get an unknown variant? Then the local wire types
  can go without a public API change.
