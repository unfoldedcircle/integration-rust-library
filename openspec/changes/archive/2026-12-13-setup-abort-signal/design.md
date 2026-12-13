# Design

## Context

Current State Analysis, measured at commit `3006c77` (`main`), paths relative to
`crates/ucr-integration/`:

- `SetupContext::aborted(&self)` (`src/setup/mod.rs:178-180`) waits on the context's
  `CancellationToken`; `abort_token()` (`:182-185`) is `pub(crate)`.
- `DeviceSetupFlow` takes the token before it lends the context to `pair` and `reconfigure`
  and races them against it (`src/setup/devices.rs:321-323`, `:411-413`, `:438`, `:476-485`),
  and checks it before a write (`:384`, `:448`).
- `show` (`src/setup/mod.rs:258-282`) drops answers to pages the flow gave up; its rustdoc is
  the only place that says the questions are cancel safe. `ask`, `ask_again` and `confirm`
  (`:206-245`) do not say it.
- The engine gives an answer the number of the page it shows when the answer arrives
  (`src/engine/core.rs:803-827`), and refuses an answer of the other kind with 400 (`:812`).
  `set_driver_user_data` carries no page reference.

## Goals / Non-Goals

**Goals:** a flow can wait for the abort next to a lent context; the cancel safety of the
questions, and its limit, are in the public docs.

**Non-Goals:** closing the late-answer window. It needs a page reference in the Integration
API.

## Decisions

### A newtype over the token

```rust
#[derive(Debug, Clone)]
pub struct AbortSignal(CancellationToken);
impl AbortSignal {
    pub async fn aborted(&self);
    pub fn is_aborted(&self) -> bool;
}
impl SetupContext {
    pub fn abort_signal(&self) -> AbortSignal;
    pub fn is_aborted(&self) -> bool;
}
```

A newtype, not the `CancellationToken` itself: a driver must not cancel the setup through it,
and `tokio_util` stays out of the public API.

### Document the late answer

Ignoring answers for a fixed time after a page would also drop fast real answers. The docs say
when it can happen (the same kind of page, an answer that crosses the next page) and what a
flow can do: give the user time before giving a question up, and check the values of a form.

## Risks / Trade-offs

- [A driver holds an `AbortSignal` after the setup] → it stays aborted or never fires; it
  holds no resource but the token.

## Migration Plan

None: additive.

## Open Questions

None.
