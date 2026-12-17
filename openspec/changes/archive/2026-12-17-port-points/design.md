# Design

## Context

Current State Analysis at commit `b47d423` (`main`), paths relative to `crates/ucr-integration/`:

- `src/entity/remote.rs:174-187`: `SendSequence` says "How many times to send each command".
- `src/entity/media_player.rs:782`: `MediaPlayerCommand::from_name`; each entity kind's
  `parse_command` maps the `uc_api` command enums, which derive `AsRefStr`, to the typed command.
- `src/integration.rs:651-686`: `shutdown_signal` and `end_request` create the signal streams
  when `run_until_shutdown` is awaited.

## Goals / Non-Goals

**Goals:** a driver knows the order of a repeated sequence, can name a typed command without a
table of its own, and stops cleanly on a signal during its start.

**Non-Goals:** `from_name` for the other kinds; a change of `run_until_shutdown`'s signature.

## Decisions

- **The order is `A B A B`: the sequence is repeated, not each command.** Decided by the
  maintainers of the Integration API. The remote entity documentation, "how many times each
  command shall be repeated", reads as `A A B B` and is corrected in the API repository. The
  Node.js library documents "repeat count of the sequence", and the Home Assistant integrations
  that the Home Assistant driver forwards `repeat` to repeat the whole list. Some Python drivers
  repeat each command and are told so. The core forwards `repeat` and defines no order. The
  library passes `repeat` on and does not send, so only the rustdoc and the example
  `long_command`, which repeated each command, change.
- **`name()` maps to the `uc_api` names** with `as_ref()`, in an exhaustive match, so a new
  variant needs a name to compile and the names are the ones `parse_command` reads. A
  `MediaPlayerCommand::Digit` above 9, which no Remote sends, is named `digit_9`. The name
  outlives the command, as a driver logs it once the device has answered (review of #164):
  `&'static str`, and `Cow<'static, str>` for `MediaPlayerCommand`, whose simple command is
  the one name that is not fixed and is copied. A test reads
  every command id of each kind and checks that `name()` returns it. The ids are listed in the
  test: `strum`'s `VariantNames` would need `strum` as a dependency.
- **`ShutdownSignal` registers the streams in `new`.** On Unix, `signal(interrupt)` and
  `signal(terminate)` are created at once, and a stream keeps a signal that comes before it is
  polled. It is a `Future`, so `run_until(signal)` needs no new method;
  `run_until_shutdown` is `run_until(ShutdownSignal::new())`, with the second signal ending the
  process as before. Elsewhere, Ctrl-C is caught once the signal is awaited, as before.
  Alternative: only a doc line pointing to `run_until` with own handlers; rejected, every driver
  would write the same code.

## Risks / Trade-offs

- [`ShutdownSignal::new` outside a Tokio runtime panics] → documented, as for Tokio's signals.
