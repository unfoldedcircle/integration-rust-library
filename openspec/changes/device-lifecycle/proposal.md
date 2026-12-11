# Proposal

## Why

Most drivers control devices that each provide several entities: a receiver with a media player,
a remote and some sensors; a Hue bridge with dozens of lights. Every existing driver writes the
same code around that: when the device is lost, set all its entities to unavailable and later
restore them; work out the one device state of the driver from its devices; connect a device
only while a Remote that is awake uses one of its entities; send the commands of a device one
after the other. This change makes the device a concept of the library.

## What Changes

- A driver adds devices and adds entities to a device. Removing a device removes its entities.
- A device has a connection state set by the driver: connected, connecting, disconnected,
  unreachable. While a device is connecting or unreachable, Remotes see its entities as
  `UNAVAILABLE`; the library keeps their attributes and shows them again when the device is
  connected.
- The device state of the driver follows the connection states of its devices.
- Each device has a "wanted" signal: whether a Remote that is awake uses one of its entities.
  The driver connects and disconnects along it.
- Commands of the entities of one device run one at a time, in the order they arrived.
- Public API added: `DeviceHandle`, `DeviceConnection`, `Wanted`,
  `IntegrationHandle::add_device`, and the `Error` variants `DuplicateDevice` and
  `UnknownDevice`.

Not in this change: a helper that connects and reconnects with backoff along the wanted signal
(`device-helpers`).

## Capabilities

### New Capabilities

- `device-lifecycle`: devices as groups of entities, their connection state and what follows
  from it for entities, the driver's device state and the wanted signal.

### Modified Capabilities

None in `openspec/specs/`. The open change `entity-registry` is amended in place: its
requirement on command ordering now excepts entities of the same device.

## Impact

- Integration API 0.20.0: no new messages. `device_state`, `entity_change`, the `connect` and
  `disconnect` events and standby are used. `device_id` stays unused on the wire: the
  Integration API supports one device per driver instance, so devices are a concept of the
  library only.
- `disconnect` and `connect` of a Remote now take part in the wanted signal.
- No new dependencies.
- Additive: entities without a device behave as before.
