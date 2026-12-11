# Proposal

## Why

The library has typed kinds for switches, buttons and voice assistants. Every other entity
type goes through `Raw`, where a driver writes feature names, attribute names and command
parameters as strings and JSON values, and a typo is only found on a Remote. Lights and sensors
are in almost every driver.

## What Changes

- Typed entity kinds `Light`, `Sensor`, `Cover`, `Climate`, `Select` and `Number`, each with its
  features, device classes, options, states, a typed attribute update and typed commands whose
  parameters are parsed and range-checked by the library.
- `NoCommands`, the command handler for kinds that have no commands (sensors).
- Public API added in `ucr_integration::entity`: the six kinds with their feature, device class,
  state, update and command types, and `NoCommands`.

Not in this change: `MediaPlayer` with media browsing, `Remote` and `IrEmitter`, which follow in
a change of their own. Features the Integration API marks as not yet available (tilt, fan,
temperature ranges) are left out.

## Capabilities

### New Capabilities

- `entity-kinds`: what a driver states about an entity of each kind, and which commands reach
  it in which form.

### Modified Capabilities

None.

## Impact

- Integration API 0.20.0: the entity types `light`, `sensor`, `cover`, `climate`, `select` and
  `number` as documented in `doc/entities/`. Nothing changes on the wire compared to `Raw`
  entities of these types.
- A Remote that does not list an entity type is not offered entities of it (entity-registry);
  `select` and `number` are newer types.
- No new dependencies. Additive.
