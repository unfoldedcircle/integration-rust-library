# Design

## Context

Current State Analysis at commit `f433fdf` (`main`), paths relative to `crates/ucr-integration/`:

- `src/integration.rs` gives a driver with a flow and no first page the page of the library
  (`DriverMetadata::with_default_setup_form`); the flow is type-erased before.
- `src/setup/devices/frame.rs`: a first setup starts with the search; the backup step is
  reachable from the menu only.

## Goals / Non-Goals

**Goals:** a restore without setting up the devices again, offered where a first setup starts.

**Non-Goals:** restoring the driver's own settings outside the device store; a hook for devices
that need a new pairing after a restore.

## Decisions

- **An option on the first page** (maintainer decision). Alternative: a checkbox on the search
  page (not there without a search page), or a library page before the search (one more page
  for every first setup).
- **The flow contributes the field** with `SetupFlow::first_page_fields`, read before the flow
  is type-erased, so the metadata stays independent of the standard flow.
- **The backup step is reused** from the start with the menu choice `Backup`: the same checks of
  the pasted text, and the store replaces the devices.

## Risks / Trade-offs

- [A driver with its own first page has no restore] → `restore_field()`, documented with the flow.
- [The Remote keeps the first page until the driver version changes] → a driver gets the new
  field with its next version.
