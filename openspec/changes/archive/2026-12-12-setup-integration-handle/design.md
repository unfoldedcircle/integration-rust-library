# Design

## Context

Current State Analysis, measured at commit `4938f23` (`fix/setup-flow-lifecycle`), paths
relative to `crates/ucr-integration/`:

- `IntegrationBuilder::setup` takes the flow before `bind` (`src/integration.rs`); the
  `IntegrationHandle` exists only after `bind`, from `Integration::handle`.
- `SetupContext` holds a sender to the engine and the `Discovery` (`src/setup/mod.rs:127-136`);
  the engine starts the flow task with both (`src/engine/mod.rs`, `Effect::StartSetup`).
- An `IntegrationHandle` is a sender to the engine, the command timeout and the `Discovery`
  (`src/integration.rs`, `struct IntegrationHandle`). The engine has all three.

## Goals / Non-Goals

**Goals:** a flow can act on the driver as any task of the driver can.

**Non-Goals:** change notifications for `ConfigStore`.

## Decisions

- **The context carries an `IntegrationHandle`** and builds its sender and discovery from it,
  instead of holding them next to it. Alternative: pass the handle to `IntegrationBuilder::setup`
  through a closure that is called at `bind`. Rejected: a second way to register a flow for
  one accessor.
- **No restriction on what the flow does with it.** A request through the handle goes to the
  engine queue like a request of any other task; the flow runs on its own task.

## Failure-Mode Analysis

| Failure | Behaviour |
|---|---|
| The flow keeps a clone of the handle after it returned | It works as any other handle: it keeps the engine queue open, not the setup. |
| The driver stops while the flow uses the handle | Requests fail with `Error::Stopped`, as for every handle. |

## Risks / Trade-offs

- [A flow adds entities and then fails] → The entities stay; the flow decides what to add
  and when, as a driver task does.

## Migration Plan

None.

## Open Questions

None.
