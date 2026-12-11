# Design

## Context

Current State Analysis, measured at commit `6b172a4` (`feat/media-player`): ten typed kinds
follow the pattern of `entity/switch.rs` and read parameters with `entity/params.rs`. `uc_api`
has the name enums `IntgRemoteFeature`, `IntgRemoteCommand`, `IntgRemoteOptionField`,
`IntgIrEmitterFeature`, `IntgIrEmitterCommand` and `IntgIrEmitterOptionField`
(`src/intg/entity.rs`). 218 unit tests, 93 end-to-end tests.

## Goals / Non-Goals

**Goals:** the two kinds, in the established pattern.

**Non-Goals:** typed builders for `button_mapping` and `user_interface` of a remote entity. They
are nested page and grid structures; a driver gives them as JSON, usually from a file it ships.

## Decisions

```rust
pub struct Remote;                   // Remote::entity(id, name), feature send_cmd by default
impl Entity<Remote> { with_features(..), with_simple_commands(..), with_button_mapping(Value), with_user_interface(Value) }
pub enum RemoteFeature { SendCmd, OnOff, Toggle }
pub enum RemoteCommand { On, Off, Toggle,
    Send { command: String, repeat: u32, delay: Duration, hold: Duration },
    SendSequence { sequence: Vec<String>, repeat: u32, delay: Duration, hold: Duration } }

pub struct IrEmitter;                // IrEmitter::entity(id, name), feature send_ir
impl Entity<IrEmitter> { with_ports([(id, name)]), with_formats(["HEX"]) }
pub enum IrEmitterCommand { Send { code: String, format: String, port: Option<String>, repeat: u32 },
                            Stop { port: Option<String> } }
```

Timing values are `Duration`s, converted from the milliseconds of the API. The defaults of the
API (repeat 1, delay 0, hold 0, format `PRONTO`) are applied by the library, so a handler never
sees a missing value. Additive.

`uc_api`'s remote command enum has `stop_send`, which the entity documentation does not list
and no feature of the documented set enables; it is answered as an unknown command until the
documentation defines it.

## Risks / Trade-offs

- [`button_mapping` and `user_interface` are unchecked JSON] → a mistake shows on the Remote. The
  documentation of the two setters links the format.

## Migration Plan

Nothing to migrate. Verification target: unit tests per kind (definition, updates, every
command with defaults and invalid parameters). Default features.

## Open Questions

None.
