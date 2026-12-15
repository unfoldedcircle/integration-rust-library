# ADR 0010 — The device state is the driver's; a device connection only affects its entities

|                |                                      |
| -------------- | ------------------------------------ |
| **Status**     | Accepted                             |
| **Supersedes** | — (none)                             |
| **Date**       | 2026-12-11                           |
| **Deciders**   | integration-rust-library maintainers |
| **Related**    | change `driver-device-state`, issue #20 |

## Context

The Integration API has one `device_state` per driver: `CONNECTED`, `CONNECTING`,
`DISCONNECTED` or `ERROR`. It dates from drivers with one device and is the state of the
integration driver as a Remote sees it. A Remote may stop talking to a driver that reports
`ERROR` or `DISCONNECTED`.

The library has devices of its own, as a group of entities with a connection that the driver
reports (`DeviceHandle::set_connection`). Its first version derived the device state of the
driver from those connections. A driver with several devices, of which some are off, then
reported a state that no Remote should act on.

## Decision

**The connection of a device never changes the device state of the driver.** It decides
only what Remotes see of the entities of that device: unavailable while the device is
unreachable, and while it connects again after that; their state otherwise. Connecting after a
connected or disconnected device keeps the states: a device that connects at once would
otherwise send a short `UNAVAILABLE` for each entity.

**The device state of the driver is `CONNECTED` while the driver runs**, unless the driver
sets another state itself. Setting it is for what concerns the driver as a whole.

**Helpers of the library report every phase of a device connection**, `Connecting`
included, so that the library can act on each of them later. What a phase shows on a Remote
is decided in one place, the entity state.

## Consequences

- A driver whose devices are all off is `CONNECTED` and its entities say what is the case.
- Entities of a device keep their state while it connects after it was connected or
  disconnected, also when a Remote wakes up and the driver reconnects: a command that
  arrives meanwhile finds no connection, and the handler answers it with
  `ServiceUnavailable`. Entities of a device that was unreachable stay unavailable until it
  is connected.
- There is no state of the driver that the library sets by itself after the start.
