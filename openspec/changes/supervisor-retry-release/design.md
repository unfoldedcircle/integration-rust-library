# Design

## Context

Current State Analysis, measured at commit `61962fc` (`main`), paths relative to
`crates/ucr-integration/`:

- `SupervisorHandle::retry` calls `Notify::notify_waiters` (`src/supervisor.rs:347-349`), which
  stores nothing: only a supervisor that waits in its `select!` at that moment sees it (`:299`).
- On release, the supervisor cancels `released` and waits up to the grace time for the function
  (`src/supervisor.rs:234-245`), whether or not the function called `connected()`.

## Goals / Non-Goals

**Goals:** no retry is lost; a release does not wait for a connect that never got through.

**Non-Goals:** interrupting a running attempt on a retry.

## Decisions

### A retry counter

The handle increments a counter in a `watch` channel. The supervisor marks it seen when an attempt
starts, and waits for a change in its wait between attempts: a retry from before the attempt is
answered by that attempt; one during it ends the next wait at once. The supervisor holds the
sender too, so dropping the handles does not end the channel.

A retry during a connection that is up also counts when the connection later fails. The
supervisor cannot tell a retry meant for the running attempt from one meant for the next, and
one attempt without its delay is cheap.

### No grace before the connection is up

The grace time lets a function close a connection cleanly. Before `Link::connected` there is
nothing to close: the supervisor drops the attempt at once, which drops what it opened.
`Link::released` therefore fires only for a connection that is up; the module example already
watches it only then.

## Risks / Trade-offs

- A connect function that opened a session with the device and wanted to end it politely before
  it called `connected` cannot. It can call `connected` as soon as the session exists.

## Verification

- `tests/supervisor.rs`: a retry while an attempt with old credentials runs makes the next
  attempt at once; a connect that hangs is ended at once on standby, and a wake connects again
  within a second. Both fail without the change.
