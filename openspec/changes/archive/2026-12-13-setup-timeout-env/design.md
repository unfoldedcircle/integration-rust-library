# Design

## Context

Current State Analysis, measured at commit `3006c77` (`main`), paths relative to
`crates/ucr-integration/`:

- `IntegrationBuilder::setup_timeout` (`src/integration.rs:417`) stores the value;
  `resolve_setup_timeout` (`:471-474`) takes it before `UC_SETUP_TIMEOUT`, which `env.rs:61-66`
  reads, and the default of 5 minutes last.
- The address, the port and message tracing follow the same rule, code first
  (`src/integration.rs` `resolve`), as the requirements of `environment-settings` say.
- The Remote sets variables such as `UC_CONFIG_HOME` and `UC_DATA_HOME` for an installed
  driver; `UC_SETUP_TIMEOUT` is defined by this library only, and the Remote does not set it.

## Goals / Non-Goals

**Goals:** a driver sets its default setup timeout, and the variable still changes it.

**Non-Goals:** changing the precedence of the address, the port or message tracing.

## Decisions

### The variable overrides, the code sets the default

`environment.setup_timeout.or(self.setup_timeout)`, then the 5 minutes. `UC_SETUP_TIMEOUT` is
set only by whoever runs the driver, to change one installation, so it is the more specific
value; the driver's value is its default. A driver that must have a fixed timeout can still
leave the variable out of its documentation, but cannot forbid it.

The other variables keep code first: a driver that sets its address in code does so to listen
somewhere else on purpose. Message tracing
could follow this change later; nobody asked for it.

## Risks / Trade-offs

- [An installation sets `UC_SETUP_TIMEOUT` and a driver relied on its own value winning] → the
  variable now applies; it is the installation's choice. Named in the changelog.
- [The rule differs from the address and tracing] → the rustdoc of `setup_timeout` and the
  requirement say it explicitly.

## Migration Plan

None.

## Open Questions

None.
