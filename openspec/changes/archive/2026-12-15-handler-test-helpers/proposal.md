# Proposal

## Why

A driver cannot test one command handler without a running driver and a simulated Remote, and it
sees the status of a `CommandError` only in the answer the Remote gets. It also cannot check the
definition it builds for an entity in a unit test (#24).

## What Changes

- With the feature `testing`: `EntityHandle::for_test(id)` returns a handle of no running driver
  and `ReportedUpdates`, which returns the attributes of each update the handle reported.
- `CommandError::status` becomes public.
- `Entity::definition()` returns the definition as a Remote receives it in `available_entities`.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `entity-commands`: a command handler can be tested alone; an entity definition can be read.

## Impact

- New public API, additive; the test handle only with the feature `testing`.
