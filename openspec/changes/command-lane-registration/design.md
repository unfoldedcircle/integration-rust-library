# Design

## Context

Current State Analysis, measured at commit `e009348` (`main`), paths relative to
`crates/ucr-integration/src/`:

- `add_with` registers the handler in the lane before the engine checks the id
  (`entity/handle.rs:105`); the engine rejects a duplicate (`engine/core.rs:473`) and an
  unknown device (`engine/core.rs:479`); on an error the add cancels the token of the new
  registration (`entity/handle.rs:125-128`).
- The lane keeps `HashMap<entity id, (handler, token)>` and replaces the entry of an id
  (`entity/worker.rs:123-125`); a job carries the entity id only and runs on whatever entry
  that id has (`entity/worker.rs:137`).
- The lane reads its control queue of 8 registrations (`entity/worker.rs:28`) only between
  jobs (`entity/worker.rs:116-135`); `Lane::register` waits when it is full
  (`entity/worker.rs:78-91`).
- Cancelled entries are dropped only when the next registration arrives
  (`entity/worker.rs:123`).
- The engine keeps `EntityLink { jobs, removed }` per entity (`engine/mod.rs:129-145`) and
  dispatches a copy of the command (`engine/mod.rs:149-170`). `Links::send` logs one text for
  a full and a closed queue (`engine/mod.rs:122`).
- The engine drops the `wanted` sender of a removed device (`engine/mod.rs:267`); a
  `DeviceHandle` keeps the receiver and its lane (`device.rs:91-98`) and does not look at
  either before it adds an entity (`device.rs:128-135`) or sets the connection
  (`device.rs:177`).

## Goals / Non-Goals

**Goals:** the defects and small points of issue #28, the stale device handle of issue #20.

**Non-Goals:** the order of commands across devices; the size of the job queue.

## Decisions

- **Registrations have a number, commands carry it.** `Lane::register` takes a number from a
  process-wide counter. The engine stores it with the entity's queue and puts it into every
  job. The lane looks the handler up by number. A duplicate can no longer touch the live entry,
  and a waiting job of a removed entity finds no handler, even when an entity with the same id
  was added since. Alternative: let the engine check the id before the lane registers.
  Rejected: a second round trip. It also leaves the remove and add race and the waiting jobs
  as they are.
- **The engine cancels the registration of an add it rejects.** It holds the token in the
  `Executor`, so success and failure are decided in one place. The add cancels the token only
  if it is dropped before the engine got the command. Sending on a Tokio queue is cancel-safe,
  so "not sent" is known exactly. A token cancelled after the engine got the command could
  remove a live entity.
- **The lane runs the handler next to its queues.** While a job runs, the lane takes
  registrations and removals. A handler that adds entities to its own device therefore never
  waits for itself. The control queue stays bounded (ADR 0002). An unbounded queue would only
  move the limit into memory.
- **Removed handlers go at once.** The lane waits for the cancellation of every token it
  holds and drops the entry when it fires.
- **A device handle looks at its `wanted` channel.** When the channel is closed, the device
  was removed: `add_*` returns `Error::UnknownDevice`, and `set_connection` does nothing, as
  documented for a removed device. Alternative: a generation number per device. Rejected: the
  closed channel already says it. The engine's check stays for a handle that races its own
  removal.

## Failure-Mode Analysis

| Failure | Behaviour |
|---|---|
| A duplicate add on a device | Fails with `DuplicateEntity`; the live entity keeps its handler. |
| The add future is dropped before the engine got it | The registration is cancelled and forgotten by the lane. |
| The add future is dropped after the engine got it | The engine adds or rejects the entity as if nobody had dropped it; a rejected registration is cancelled by the engine. |
| A handler adds many entities to its own device | The lane registers them while the handler runs. |
| Remove and add with the same id while commands wait | The waiting commands are answered 404; the new handler gets only its own. |
| A handler panics or times out while registrations arrive | The registrations are kept; the panic or timeout is reported as before. |
| An old `DeviceHandle` after remove and add of its device | `add_*` returns `UnknownDevice`, `set_connection` does nothing. |

## Risks / Trade-offs

- [The lane waits for the cancellation of every handler it holds] → One small future per
  entity of the lane; it ends when the entity is removed or the lane ends.
- [An old handle that adds while its device is being removed] → The engine's existing check
  answers `UnknownDevice` if the device is gone; if a device with the same id was added in the
  same moment, the entity lands on the old lane. This is the driver racing itself, and is
  documented.

## Migration Plan

None. No public signature changes; the behaviour of an old device handle is stricter.

## Open Questions

None.
