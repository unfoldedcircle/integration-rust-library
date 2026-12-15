# Design

## Context

Current State Analysis at commit `cb2c9e5` (`main`), paths relative to `crates/ucr-integration/`:

- `EntityHandle::new` (`src/entity/handle.rs`) is `pub(crate)`; `update` sends an input on the
  engine's command channel.
- `CommandError::status` (`src/entity/mod.rs`) is `pub(crate)`; `Entity.def` is private.

## Goals / Non-Goals

**Goals:** a handler test without a driver; the status and the definition in a unit test.

**Non-Goals:** typed updates in the test (the attributes by their wire names are what the Remote
gets); a test of `redefine` or `remove`, which need the engine.

## Decisions

- **The test handle sends to a channel the test reads**, instead of an engine: `update` works as
  it does in a driver, and the other calls fail with `Error::Stopped`, as with a stopped driver.
- **Behind `testing`**, like `SetupScript`: a handle of no driver has no use in a driver.
- **The definition as JSON**, the form of `available_entities`: no new public type for the
  definition, which ADR 0003 keeps behind the typed API.

## Risks / Trade-offs

- [A test that never reads the updates] → at most 256 wait; the doc names the limit.
