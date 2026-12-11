# Proposal

## Why

After the entity-kinds and media-player changes, two entity types whose commands reach a driver
still go through `Raw`: the remote entity, which the receiver and set-top-box drivers use for
their button commands, and the IR emitter. Their commands have parameters (repeat, delay, hold,
port, format) that a driver should not parse by hand.

## What Changes

- Typed entity kinds `Remote` and `IrEmitter` with their features, options, states, updates
  and commands.
- Public API added in `ucr_integration::entity`: `Remote`, `RemoteFeature`, `RemoteState`,
  `RemoteUpdate`, `RemoteCommand`, `IrEmitter`, `IrEmitterState`, `IrEmitterUpdate`,
  `IrEmitterCommand`.

Not in this change: typed builders for the button mapping and the user interface pages of a
remote entity, which are given as JSON; the web view entity, whose commands never reach a
driver and which stays on `Raw`.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `entity-kinds`: two more kinds. The capability comes from the open change `entity-kinds`;
  this change adds requirements to it.

## Impact

- Integration API 0.20.0: entity types `remote` and `ir_emitter` as documented in
  `doc/entities/`. Nothing changes on the wire compared to `Raw` entities of these types.
- No new dependencies. Additive.
