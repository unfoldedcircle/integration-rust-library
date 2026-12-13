# Design

## Context

Current State Analysis, measured at commit `cb342d7` (`main`), paths relative to
`crates/ucr-integration/`:

- `subscribe_events` (`src/engine/core.rs:1382-1408`) collects every entity the Remote was not
  subscribed to, subscribes, answers, and sends one `entity_change` per entity that is now
  subscribed and of a type the Remote supports.
- `get_entity_states` (`src/engine/core.rs:1416-1436`) answers with the states of the subscribed
  entities and clears what the Remote missed in standby.
- `Session` (`src/engine/core.rs:256`) keeps per Remote its subscriptions and standby; nothing
  records whether the Remote read the states.

Seen in the logs of issue #18 (Remote 3, firmware 2.13 and 2.14): at the start of a session the
Remote subscribes to all entities and requests the states, mostly in that order, in 6 of 14
sessions the other way round.

## Goals / Non-Goals

**Goals:** a Remote gets each state once at the start of a session, in either order of the two
requests; a later subscription (a newly configured entity) still brings its state.

**Non-Goals:** throttling events in general; holding back the response to `get_entity_states`.

## Decisions

### Send on subscribe only after the first read

The session records `read_states` when the Remote requests `get_entity_states`. A subscription
before that sends nothing, since the response that follows carries the states. A subscription
after that sends the state of each entity it newly subscribed to: the Remote read the states
before it subscribed, so it has none for them.

Alternatives: always sending (today) doubles the states at the start of a session; never
sending breaks the order where the read comes first; waiting a moment for a read needs a timer
in the engine and still guesses.

### Go through the requested ids

With listed ids the engine looks up only those ids that were not subscribed (each once), not
every entity. With an empty list, which subscribes to all, it goes through all entities as
before.

## Risks / Trade-offs

- A Remote that subscribes and never reads the states shows no state until a change. The Remote
  reads them at the start of every session; before #57 the library did not send states on
  subscribe at all.
- The underlying limit is the Remote's queue for driver events; this change removes the doubled
  burst, not the limit.

## Failure Mode Analysis

| Failure | Effect | Handling |
|---|---|---|
| Subscribe before read | no events | the response carries the states |
| Read before subscribe | empty response | the subscription sends the states |
| Subscribe in standby | none sent; the request ends the standby | as before |
| Unknown or duplicate ids | skipped, sent once | lookup and dedup |

## Verification

- Unit tests: no states on subscribe before the read; states after the read for listed ids,
  each once, and for all; existing type filter.
- End-to-end: `tests/entities.rs` reads, then subscribes and gets the event.
