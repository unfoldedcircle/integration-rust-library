# Design

## Context

Current State Analysis, measured at commit `1ea218c` (`fix/command-lane-registration`), paths
relative to `crates/ucr-integration/src/`:

- `OUTBOUND_QUEUE` is 256 (`engine/mod.rs:34`); the transport creates the queue of a connection
  with it (`transport.rs:170`) and writes one `Outbound` per receive (`transport.rs:196-206`).
- The engine handles one command per step and works off its effects in a loop
  (`engine/mod.rs:318-325`); each `Effect::Send` and `Effect::Close` goes to `Links::send`, which
  `try_send`s it and closes the connection when the queue is full (`engine/mod.rs:119-133`).
- The loop does not yield, so the writer of a connection cannot empty the queue while the engine
  fills it: the bound counts the messages of one step.
- Steps with one message per entity: the end of standby (`entity_change` for every changed,
  subscribed entity), a connection change of a device, and `entity_available` for many added
  entities.

## Goals / Non-Goals

**Goals:** a Remote that reads is not disconnected because of one large step. A Remote that does
not read is still disconnected.

**Non-Goals:** a setting for the bound; the write timeout.

## Decisions

- **One queue item per step and connection.** `Links` collects the `Outbound`s of a step per
  connection and sends each batch with one `try_send` at the end of the step. The queue carries
  `Vec<Outbound>`; the writer writes the messages of a batch in order and stops at a close.
  Alternative: a setting (#24). Rejected: the right value depends on the user's entities.
  Alternative: yield to the writer between messages. Rejected: the engine would wait for a
  Remote, against ADR 0002.
- **The bound stays 256.** It now counts steps. A Remote that does not read for 256 steps is
  disconnected, as a Remote that did not read 256 messages was before; a reading Remote empties
  a batch at the speed of its socket.

## Failure-Mode Analysis

| Failure | Behaviour |
|---|---|
| One step sends thousands of messages to a reading Remote | One batch; the writer sends them one after the other. |
| A Remote stops reading | Its queue fills with batches; after 256 it is closed, as before. |
| A step sends messages and then a close | Both are in one batch, in order; the writer sends the messages, then closes. |
| The writer ends while batches wait | The engine sees a closed queue at the next step and drops the link, as before. |

## Risks / Trade-offs

- [Memory of a slow Remote is bounded by steps × messages per step] → A step sends at most one
  message per entity and Remote request; 256 steps of a driver with many entities is the same
  order as the attribute cache the driver keeps anyway.

## Migration Plan

None.

## Open Questions

None.
