# Proposal

## Why

#159, three smaller points from the port of a driver:

1. The order of a repeated command sequence is not stated: `[A, B]` with `repeat: 2` can be
   sent as `A A B B` or `A B A B`, and a ported driver got it wrong.
2. A handler gets only the typed command, not its command id, so a driver that names the command
   in a log line or an error text keeps a table of names that can drift from the library.
3. `run_until_shutdown` sets the signal handlers only when it is called. A SIGTERM during the
   start of the driver, which the Remote can send, ends the process without a clean stop.

## What Changes

- The rustdoc of `RemoteCommand::SendSequence` states the order: each command is repeated before
  the next, `A A B B`, as the remote entity documentation says ("how many times each command
  shall be repeated") and as the existing drivers send it.
- `name()` on every typed command enum returns its command id of the Integration API; a simple
  command returns its name.
- `ShutdownSignal`: catches Ctrl-C and SIGTERM from its creation on, and is a future for
  `run_until`. `run_until_shutdown` uses one. The template creates it first in `main`.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `entity-commands`: a typed command names its command id.
- `websocket-server`: a stop signal during the start is kept.

## Impact

- API: additive. `name()` on ten enums, the type `ShutdownSignal`.
