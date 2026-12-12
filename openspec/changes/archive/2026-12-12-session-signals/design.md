# Design

## Context

Current State Analysis, measured at commit `541fdae` (`main`), paths relative to
`crates/ucr-integration/src/`:

- `SetupContext::show` sends the page and takes the next answer from a queue of one
  (`setup/mod.rs:253-263`, `:296`); the engine drops an answer that finds the queue full
  (`engine/mod.rs:362-367`).
- The core accepts one answer while a page is shown (`engine/core.rs:795-828`); it does not
  know which page of the flow the answer is for.
- `VoiceSession` holds the abort token and uses it in `next_chunk` only
  (`voice/session.rs:105`, `:166-174`).
- `voice_start` for an entity with a running session is answered with 503, whoever sends it
  (`engine/core.rs:937-944`).

## Goals / Non-Goals

**Goals:** the three points of the proposal.

**Non-Goals:** several sessions of one entity at a time.

## Decisions

- **Page numbers from the context.** `Input::SetupPage` carries a number, the core keeps the
  number of the page shown last and puts it into `Effect::SetupReply`. The context empties the
  queue before it shows a page and drops answers with another number. The queue has room for
  two: an answer the core accepted for a page the flow gave up, and the answer to the page it
  shows.
- **Replace only for the same Remote.** The same Remote sending `voice_start` again has given
  up its session. Another Remote is a real second user of the entity; it keeps getting 503 so
  that it does not cut off someone who is speaking.
- **The old session ends silently,** as with a disconnect: the Remote has moved on to the new
  session, and an error event for the old one could show an error to the user.

## Failure-Mode Analysis

| Failure | Behaviour |
|---|---|
| A flow gives up a page and the answer comes late | The answer is dropped with a debug log; the next page gets its own answer. |
| A Remote sends `voice_start` twice | The first handler is aborted, a warning is logged, the second session runs. |
| Another Remote sends `voice_start` | 503, as before. |

## Risks / Trade-offs

- [A handler that ignores the abort keeps working for up to 5 seconds] → As with a disconnect;
  `aborted()` lets it stop at once.

## Migration Plan

None.

## Open Questions

None.
