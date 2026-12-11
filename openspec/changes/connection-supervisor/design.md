# Design

## Context

Current State Analysis, measured at commit `6c75271` (`feat/device-discovery`), paths relative
to `crates/ucr-integration/`:

- `DeviceHandle::wanted` (`src/device.rs:193`) returns a `Wanted` over a `watch` channel of
  `bool`. The engine sets it when the value changes (`src/engine/core.rs:1064`,
  `src/engine/mod.rs:337`). A watch channel keeps the last value only, so false and true in
  quick succession can look like no change.
- Whether a Remote uses a device is computed for all Remotes together
  (`src/engine/core.rs:1070`). A Remote that wakes up while another one uses the device
  changes nothing.
- The rustdoc of `DeviceHandle` and `examples/device.rs` show the loop a driver writes itself.
  It reports `Connecting` for each connect, which shows the entities as unavailable.
- 373 tests with the default features.

Input from the first driver developer (issues #18 and #20): both drivers reconnect or refresh
the device at each wake and start their backoff over; one also tries again after refused
credentials at a wake. Both stopped reporting `Connecting` for a wake.

## Goals / Non-Goals

**Goals:** a driver writes one function, "connect and stay connected"; no state flicker at a
wake; a wake is never missed; delays as in `ucr-ws-client`.

**Non-Goals:** changing what `Connecting` and `Unreachable` do to the entities or to the
device state of the driver; holding back `get_entity_states` while a device connects; a
stream of Remote session events. They belong to the work on the reported issues.

## Decisions

### The wake signal is a count in the engine

The core remembers per Remote the devices it uses (`Session::using`). `refresh_wanted`
compares: a device a Remote uses now and did not use before is a wake of that device, which
the core reports with the effect `Woken`. The engine counts the wakes in the watch channel,
next to the value. A count cannot be merged away the way a value can: whoever looks later
sees that it changed.

A wake is therefore: `exit_standby`, `connect` after `disconnect`, a new connection that
subscribes, and the first subscription to an entity of the device. In each case a person is
about to look at the device.

`Wanted` keeps what its owner saw last (value and count) instead of relying on the version of
the channel. `changed` waits until the value differs from the one seen, so a wake does not end
it. Before, the first `changed` of a new `Wanted` returned at once if the value had ever
changed; now it waits for a change after `DeviceHandle::wanted` was called.

Alternative: a separate channel per device for wakes. Rejected: two channels can be read in
an order that does not match what happened.

### Public API (additive)

```rust
impl Wanted { pub async fn woken(&mut self) -> Result<(), Error>; }

// ucr_integration::supervisor
pub struct Supervisor;     // new(&DeviceHandle) .backoff(initial, max) .stable_after(d) .release_grace(d)
impl Supervisor {
    pub fn run<F, Fut>(self, connect: F) -> SupervisorHandle
    where F: FnMut(Link) -> Fut + Send + 'static,
          Fut: Future<Output = Result<(), ConnectError>> + Send + 'static;
}
#[derive(Clone)] pub struct SupervisorHandle;   // retry()
pub struct Link;           // device() ; async connected() ; async released() ; async woken()
#[non_exhaustive] pub enum ConnectError { Unreachable(String), Unauthorized(String) }
```

```rust
Supervisor::new(&device).run(move |link| async move {
    let mut tv = Tv::connect(address).await.map_err(|e| ConnectError::Unreachable(e.to_string()))?;
    link.connected().await;
    loop {
        tokio::select! {
            () = link.released() => return Ok(tv.close().await),
            () = link.woken() => tv.refresh().await,
            event = tv.next() => player.update(event?).await,
        }
    }
});
```

- **One function for one connection.** It returns when the connection is over: `Ok` when it
  closed it or the device did, an error when the device cannot be reached or refuses the
  credentials. Alternative: a trait with `connect`, `run` and `disconnect`. Rejected: three
  methods share the connection object, which a single async function keeps on its stack.
- **`Link::released` and a grace time** (default 5 s, as for setup flows and voice sessions)
  instead of only dropping the future: a device session often needs a goodbye, which a `Drop`
  cannot send.
- **Each attempt runs in a task of its own**, so a panic in the connect function is a failed
  attempt and not the end of the supervisor.
- **The supervisor ends** when the device is removed or the driver stops. Dropping the
  handle does not end it, as with `DeviceHandle`.

### Which connection the supervisor reports

| Moment | Connection | Why |
|---|---|---|
| An attempt starts | unchanged | `Connecting` would show the entities as unavailable at each wake (issue #20). |
| `Link::connected` | `Connected` | |
| An attempt failed, or the supervisor waits before the next one | `Unreachable` | The entities cannot be used. |
| The function returned after it was released | `Disconnected` if the connection was up, else unchanged | A device that could not be reached stays unreachable while no Remote looks. |

### Delays

As `ucr-ws-client`: initial 500 ms, factor 2, maximum 30 s, each shortened by a random part of
up to 20 %, and the count of attempts starts over after a connection was up for 30 s. The
first attempt and the one after such a stable connection have no delay. The random part comes
from `std::collections::hash_map::RandomState`, which is seeded per instance by the standard
library; `ucr-ws-client` uses `fastrand`, which would be a new dependency here for one number.
The stable time is measured from `Link::connected`.

A wake and `SupervisorHandle::retry` end a wait and start the count over. `retry` only acts
on a supervisor that waits (for a delay or after refused credentials).

Refused credentials: no timer. A wake tries once more, as the Apple TV driver does; a device
whose credentials were renewed on its side comes back without a setup. One attempt per wake
is too few to lock an account.

## Failure-Mode Analysis

| Failure | Behaviour |
|---|---|
| The connect function panics | The task of the attempt ends, logged as an error, counted as a failed attempt. |
| The connect function ignores `released` | Ended after the grace time. |
| The connect function never calls `connected` but stays | The device keeps its connection; nothing is reported. Documented. |
| The device is removed, or the driver stops, while connected | The function is released, then ended after the grace; the supervisor ends. |
| Wanted changes to false and back while the function closes | The supervisor waits for the function, then starts the next attempt at once (a wake). |
| A Remote flaps between standby and awake | Each wake is one attempt at most; while connected nothing happens but `Link::woken`. |
| `retry` while connected | No effect. |

## Risks / Trade-offs

- [Without `Connecting`, entities show their last state while an attempt runs, and a command
  in that time fails in the handler of the driver] → Accepted: it is what both drivers do,
  and an attempt that fails sets the device to unreachable.
- [The first subscription to a device counts as a wake, also in the middle of a session] →
  Accepted: the supervisor acts on a wake only while it waits.
- [`Wanted::changed` behaves differently for the first call] → It is the behaviour its rustdoc
  describes, and nothing is released yet.

## Migration Plan

Additive. A driver with its own loop keeps it or replaces it with a supervisor.

## Open Questions

None that block. Whether a device that connects should hold back `get_entity_states` for a
moment (issue #18) is decided with the reported issues; the supervisor knows when an attempt
runs and could feed such a state.
