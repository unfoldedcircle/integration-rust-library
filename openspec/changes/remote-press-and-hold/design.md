# Design

## Context

- The Remote, for an entity with the feature `stop_send`: `send_cmd` with `press: true` and
  `repeat` while a button is held, from the remote screen and on-screen pages; the activity
  screen does not add `press` (remote-ui#69 item 2). The repeats with `press` come from the
  first auto-repeat on, about 600 ms after the press. A held button must get no tap before its
  hold, as for IR: a long press of OK on a TV opens a context menu, a tap launches the app. The
  UI sends the tap at the release for IR and for on-screen buttons, but still at the press for a
  physical button of an integration's remote entity (remote-ui#127): that is fixed in the UI, not
  here, because the library cannot tell a tap from the start of a hold without delaying every
  tap. `stop_send` at every release, without parameters; the core-api draft has
  `{ command }`. Mandatory stop conditions of the draft: `stop_send`, the WebSocket closed,
  standby, no follow-up within 300 ms.
- Commands of a device run one at a time, FIFO, in a lane
  (`crates/ucr-integration/src/entity/worker.rs`, `run`); a job not started before its deadline
  is answered `Timeout` and not run. The engine's sans-IO core (`engine/core.rs`) owns sessions,
  standby, entities with their device and features, and has a timer pattern
  (`StartAuthTimer` / `AuthTimeout`).

## Goals / Non-Goals

**Goals:** one typed interface for a held button; the stop conditions in one place; a release
that takes effect promptly; no key left held; the order of the commands of a device unchanged.

**Non-Goals:** turning the activity screen's plain `repeat: 4` stream into a hold (a UI change,
remote-ui#69 item 2); a configurable keep-alive limit (the draft makes 300 ms mandatory).

## Decisions

- **Advertised now, per entity.** `with_press_and_hold()` adds `stop_send`; the documentation
  says the API is a draft. Decided by the maintainers (#170).
- **The hold state lives in the core**, by lane (the device of the entity, or the entity
  alone): the first `send_cmd` with `press: true` and a command starts a hold and is dispatched
  with a `HoldStart`; later ones of the same entity and command are answered `OK` by the core
  and restart the keep-alive timer, without reaching the queue. A hold ends with
  `Effect::EndHold { hold, reason }` on: `stop_send` of the entity (`Released`, answered `OK`;
  without a command, or with the held one), the keep-alive timer (`KeepAliveTimeout`), a
  disconnect, the `disconnect` event or standby of the holding Remote (`RemoteGone`), any other
  command for an entity of the lane (`Replaced`, before that command is dispatched), the removal
  of the entity (`Removed`), and the end of the engine (`Shutdown`).
- **No reordering: the release is the second phase of its hold, not a queue item.** A priority
  path for `Hold` / `Release` / `Stop` was rejected by the maintainers: changing the order of
  commands is risky. Analysed alternatives, with a Fable analysis:
  - the release as a normal FIFO job: other commands could sit between hold and release, and a
    full queue (503) could leave a key held;
  - the release cancelling the running `Hold` future: dropping at an await point may leave the
    device half told, and a release is needed anyway;
  - a hold slot outside the lane with a mutex: a second ordering mechanism.

  Chosen: **a hold owns its lane.** The engine attaches a `HoldTicket` to the `Hold` job; `EndHold`
  ends the ticket and never touches the queue, so it cannot fail on a full queue. The lane keeps
  the hold whose handler got the `Hold` as `active`, and runs its `Release`:
  - when the ticket ends, while the lane is idle;
  - before any other job of the lane (`Replaced`, if the engine has not ended it yet), so the
    guarantee does not depend on the engine's timing;
  - at the removal of the entity (the hold keeps its own reference to the handler), and when
    the queue closes (`Shutdown`).
  A `Hold` dequeued with its ticket ended is answered `OK` and not passed on: the hold ended
  while it waited, the device was never told to hold the key, and nothing is released. The time
  a `Hold` waited shortens the hold instead of delaying its release; the keep-alive timer is the
  timer that bounds it. After a `Hold` handler ran, `active` is set whatever its outcome (error,
  timeout, panic): the device may have started the long press.
- **`Stop` is an ordinary FIFO job.** It must run after the `Send`s that arrived before it, or
  their repeats would start after it.
- **`ReleaseReason::Removed`** for an entity removed during a hold: none of the other reasons
  fits. Decided by the maintainers.
- **Release at shutdown:** after its loop the engine ends all holds with `Shutdown` and waits up
  to 1 s for the lanes to release them (`Workers::release_all`); a lane releases its hold also
  when its queue closes.
- **No shorter deadline for `Hold`:** a hanging `Hold` handler delays its release up to the
  command timeout; the documentation tells the driver to start the long press and return.
- **Delivery to the typed handler:** a hidden `EntityKind::held(command, release)` makes the
  `Hold` or `Release` of a kind; only `Remote` has them.

## Risks / Trade-offs

- A hold owns the whole lane: a command of another entity of the device, from a second Remote
  or a running macro, ends it (`Replaced`); the next keep-alive starts a new hold. Documented.
- A `Hold` answered 503 because the lane's queue is full: the core still answers the
  keep-alives until the release, so the press is lost, as any command on a full queue.
- A `stop_send` after the library ended a hold (after `KeepAliveTimeout`, say) reaches the
  driver as `Stop`; harmless.
- The release at shutdown is best effort within 1 s.
