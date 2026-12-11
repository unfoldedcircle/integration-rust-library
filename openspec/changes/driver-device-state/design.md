# Design

## Context

Current State Analysis, measured at commit `29b7ef6` (`main`), paths relative to
`crates/ucr-integration/`:

- `Core::aggregate_device_state` (`src/engine/core.rs:1051`) sets the device state of the
  driver from all devices: connected if one is, else connecting, else error if one is
  unreachable, else disconnected. It runs after each `set_connection`
  (`src/engine/core.rs:1087`) and after a device is removed (`src/engine/core.rs:451`), and
  overwrites what the driver set.
- The device state starts as `Disconnected` (`src/engine/core.rs:404`).
- The rustdoc of `DeviceHandle` describes the derived state (`src/device.rs:53`); the
  rustdoc of `IntegrationHandle::set_device_state` says the state stays until it is set.
- The living specs require both: `device-lifecycle` ("The driver's device state follows its
  devices") and `driver-information` ("Before the driver sets a state, it is
  `DISCONNECTED`").

Decision of the maintainers in the review of pull request #35, quoted in substance: the
device state is meant for the integration driver and does not work per device; reporting
`ERROR` or `DISCONNECTED` can lead to a total loss of communication from the Remote; a
device connection never changes it; the default is `CONNECTED`; entities must show the
correct state, so they stay unavailable while their device connects.

## Goals / Non-Goals

**Goals:** the driver state is only what the driver says; a running driver is `CONNECTED`.

**Non-Goals:** changing what `Connecting` and `Unreachable` do to entities; a state per
device on the wire, which the Integration API does not have.

## Decisions

- **Remove the aggregation**, not make it optional. There is no case in which the derived
  state is right for a driver with several devices, and a driver with one device sets the
  state itself if it wants to.
- **`CONNECTED` at the start.** A driver that runs and answers is connected in the sense of
  the API. Alternative: keep `DISCONNECTED` and let each driver set `CONNECTED`. Rejected:
  every driver would have to, and forgetting it is the failure this change removes.
- **`set_device_state` is unchanged.** It is the one way the state changes.
- **The supervisor reports `Connecting`** when it starts an attempt, also the one right
  after a stable connection ended. Its table of states becomes: an attempt starts,
  `Connecting`; `Link::connected`, `Connected`; an attempt failed or the supervisor waits,
  `Unreachable`; released after a connection that was up, `Disconnected`. The maintainers
  want every phase reported, so that the library can react to each of them later; what a
  phase shows on a Remote is decided by the entity state alone.

## Failure-Mode Analysis

| Failure | Behaviour |
|---|---|
| All devices of a driver are off or unreachable | The driver is `CONNECTED`; the entities are unavailable or keep their state, by device connection. |
| A driver wants to report that it cannot work at all | It calls `set_device_state(Error)`; no device connection takes that back. |
| A Remote sends `connect` or `get_device_state` before the driver did anything | It is answered `CONNECTED`. |
| A Remote wakes up and a supervised device reconnects | The entities are unavailable until the connection is up, then show their state again. |

## Risks / Trade-offs

- [A driver that relied on the derived state reports `CONNECTED` now] → That is the intent;
  nothing is released, and the changelog names it.

## Migration Plan

No release has the old behaviour. Verified with unit tests of the core and the end-to-end
tests of the device state and of devices.

## Open Questions

None.
