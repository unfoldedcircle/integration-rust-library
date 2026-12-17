# Proposal

## Why

#170: the Remote sends a held button of a remote entity as a stream of `send_cmd` requests, each
with `repeat: 4`, and a held volume key overshoots: every request still runs its repeats after
the release. To an entity with the feature `stop_send` it sends `send_cmd` with `press: true`
about every 150 ms while the button is held, and `stop_send` at the release, today without
parameters. The SDK never advertised `stop_send`, so no driver saw these, and a driver that
wanted a native long press had to guess holds from `repeat` and keep its own timers. The
Android TV and Apple TV drivers both need a long press (`START_LONG` … `END_LONG`).

## What Changes

- `Remote::entity(..).with_press_and_hold()` and `RemoteFeature::PressAndHold`: the entity has
  the feature `stop_send`.
- `RemoteCommand::Hold { command }`, once per held button, and
  `RemoteCommand::Release { command, reason: ReleaseReason }`, exactly once after each `Hold`
  the handler got. `ReleaseReason`: `Released`, `KeepAliveTimeout`, `RemoteGone`, `Replaced`,
  `Removed`, `Shutdown`.
- `RemoteCommand::Stop { command: Option<String> }`: a `stop_send` while nothing is held.
- The library answers the repeated requests of a held button itself, ends a hold by its stop
  conditions, and keeps the order of the commands of a device: a hold owns its device's lane
  until its release.
- The example `long_command` sends a held command until its release.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `entity-kinds`: a remote entity can have press-and-hold.

## Impact

- API: additive. New variants of the non-exhaustive `RemoteCommand` and `RemoteFeature`, the
  type `ReleaseReason`, `Entity<Remote>::with_press_and_hold`. `RemoteCommand::Stop` replaces the
  `unknown command` answer to `stop_send`, which the Remote sends only to entities with the
  feature.
- Code: `entity/remote.rs`, `entity/worker.rs` (the hold slot of a lane), `engine/core.rs` (hold
  state, keep-alive timer, stop conditions), `engine/mod.rs` (tickets, timer, release at
  shutdown), `entity/mod.rs`, `device.rs`; tests in `engine/core.rs`, `entity/worker.rs`,
  `tests/press_and_hold.rs`.
- Docs: the entities chapter of the book, the example `long_command`, CHANGELOG.
