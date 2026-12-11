# Proposal

## Why

A driver exists to offer entities to the Remote. The existing Node.js and Python wrappers model
them as two pools, available and configured: a state update for an entity that is not in the
configured pool is dropped, subscriptions are shared by all Remotes, attributes are untyped maps,
and an entity that appears after the Remote subscribed is never updated. Dynamic drivers (Hue,
Roon, Home Assistant) work around all of it by hand. This change gives the library one entity
registry that the driver can change at any time, with the state kept by the library.

## What Changes

- One registry of entities. A driver adds an entity with its command handler, updates its
  definition and removes it at any time; Remotes that support it are told with `entity_available`
  and `entity_removed`.
- `get_available_entities`, with the type filter, limited to the entity types a Remote supports.
- Subscriptions per Remote (`subscribe_events`, `unsubscribe_events`), remembered for entities
  that do not exist yet.
- The library caches every attribute update, sends `entity_change` with only the changed
  attributes to the Remotes that subscribed, answers `get_entity_states` from the cache, and
  after standby sends a Remote what it missed.
- `entity_command` is parsed into a typed command and handed to the entity's handler, in order
  per entity, with a deadline; errors and panics of a handler become error responses.
- Typed entity kinds `Switch` and `Button`, and `Raw` for every other entity type until its
  typed kind exists.
- Public API added: `Entity<K>`, `EntityHandle<K>`, `EntityKind`, `CommandHandler`,
  `CommandError`, `Switch`, `SwitchFeature`, `SwitchDeviceClass`, `SwitchState`, `SwitchUpdate`,
  `SwitchCommand`, `Button`, `ButtonCommand`, `Raw`, `RawUpdate`, `RawCommand`,
  `IntegrationHandle::add_entity`, `IntegrationBuilder::command_timeout`, and the `Error`
  variant `DuplicateEntity`.

Not in this change: devices (grouping entities, availability of a device for all its entities,
connecting on demand), the other typed entity kinds, media browsing.

## Capabilities

### New Capabilities

- `entity-registry`: which entities a driver offers, and how Remotes learn about them and about
  changes to them.
- `entity-state`: how attribute changes of entities reach the Remotes that want them.
- `entity-commands`: how a command of a Remote reaches the driver's code and how the outcome is
  reported.

### Modified Capabilities

None. (`ws-server-core` is not archived yet; nothing of its requirements changes: requests this
change adds were answered as unsupported before.)

## Impact

- Integration API 0.20.0 messages: `get_available_entities`, `available_entities`,
  `subscribe_events`, `unsubscribe_events`, `get_entity_states`, `entity_states`,
  `entity_command`, `entity_change`, `entity_available`, `entity_removed`.
- `entity_available` and `entity_removed` need a Remote that lists the `webview` entity type
  (the Integration API uses it as the marker). Older Remotes are not sent these events and see
  the change when they request the available entities again.
- A Remote that reports its supported entity types is only offered entities of those types; the
  Remote would reject the whole `available_entities` response otherwise.
- No new dependencies.
- `uc_api`'s `EntityCommand`, `EntityChange` and `AvailableIntgEntity` have a closed
  `entity_type` enum, so the library carries local wire types with a string entity type.
