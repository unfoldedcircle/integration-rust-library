# Design

## Context

Current State Analysis, measured at commit `637a4e2` (`main`), paths relative to
`crates/ucr-integration/`:

- The engine puts a command into the lane of its device (`src/engine/mod.rs:189`); the lane runs
  one `Job` at a time (`src/entity/worker.rs:160-212`).
- `execute` wraps the handler call in `tokio::time::timeout(deadline, …)` (`src/entity/worker.rs:225`):
  the time starts when the lane takes the job, not when the command arrived.
- The handler docs (`src/entity/handle.rs:131-139`) say that commands of a device wait for each
  other, not what to do with long work. `examples/long_command.rs:49-51` stops a send with
  `AbortHandle::abort`.

## Goals / Non-Goals

**Goals:** a command is answered within the timeout from its arrival; a command the Remote no
longer waits for does not run.

**Non-Goals:** handlers that run concurrently on one device; giving the handler its deadline.

## Decisions

### The deadline from the arrival

`Job::arrived` is the engine's time when it hands the command to the lane. The lane computes
`arrived + timeout` and uses `timeout_at`. If that time is over when the lane takes the job, it
answers 408 and does not call the handler, with a warning in the log.

### Docs and example

The handler docs say to return when the device took the command and to start longer work in a
task, stopped by the next command between two steps. The example uses a `CancellationToken`: the
loop checks it before each send and waits for it during the pause, so a send always completes.

## Risks / Trade-offs

- A driver whose commands regularly wait long now gets 408 for commands it used to run late.
  That is the point: the Remote got 408 or no answer before as well.

## Verification

- Lane unit tests with the paused clock: a command behind a handler that hangs is answered 408
  without its handler (fails without the change); a command that waited 95 of 100 ms times out
  after 5 ms.
