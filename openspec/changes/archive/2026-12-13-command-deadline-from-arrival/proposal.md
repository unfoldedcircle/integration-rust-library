# Proposal

## Why

The commands of a device run one after another. The command timeout counted from the start of
the handler call, so a command that waited 9 seconds behind a slow one still got 10 seconds
afterwards, long after the Remote stopped waiting for the answer. And it then ran: a volume step
pressed 12 seconds ago changed the volume now (issue #21).

The handler docs also did not say what a driver does with work that takes long, and the
`long_command` example stopped a running send with `abort()`, which can cut a write to the device
in the middle. Example code is copied.

## What Changes

- The command timeout counts from the arrival of the command. A command whose time ran out while
  it waited is answered as timed out and its handler is not called.
- The `CommandHandler` docs say to return as soon as the device took the command and to start
  longer work in a task of its own; `IntegrationBuilder::command_timeout` says when the time
  counts from.
- The `long_command` example stops between two sends with a `CancellationToken`.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `entity-commands`: the deadline counts from the arrival; a command that ran out of time while
  waiting is not run.

## Impact

- Integration API: no new messages. A Remote gets the timeout for a late command no later than
  before.
- No new crates, no public API change.
