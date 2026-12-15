# Design

## Context

Current State Analysis at commit `f433fdf` (`main`), paths relative to `crates/ucr-integration/`:

- `src/setup/devices/runner.rs`: the search leaves out candidates with `DeviceStore::contains`,
  `check_id` refuses a paired device with the id of a configured one. Both compare `id()`.
- `SetupError::already_configured()` carries no message.

## Goals / Non-Goals

**Goals:** a device with several ids is not added twice; the user learns which configured device
it is.

**Non-Goals:** replacing a configured device under its new id (re-pairing a device with a stale
id is a separate feature), and matching in configure mode or in the store's own id checks.

## Decisions

- **Refuse in add mode** (maintainer decision). Alternatives: replace the stored device under the
  new id (its entity ids change, so the Remote's configured entities break without a warning), or
  ask the user (one more page and text).
- **The configured device decides** with `matches`, since it holds the ids it has known.
- **One named device in the message.** When a search finds only configured devices and more than
  one, the error stays without a message.

## Risks / Trade-offs

- [A `matches` that returns `true` too often hides a new device] → the default stays `id()`
  equality; the doc names the use.
