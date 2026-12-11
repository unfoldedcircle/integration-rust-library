# Design

## Context

Current State Analysis, measured at commit `bf93c4b` (`test/api-contract`), paths relative to
`crates/ucr-integration/`:

- `logging::init_with_level` (`src/logging.rs:187`) takes a non-empty `JOURNAL_STREAM` as
  "systemd sends the output to the journal" and then formats lines with a priority prefix
  (`Journal`, `src/logging.rs:223`); otherwise lines for a terminal.
- The level is a `reload` layer under the output layer (`src/logging.rs:207`), which
  `LogHandle` changes.
- systemd documents `JOURNAL_STREAM` as the device and inode number of the standard output or
  standard error stream that is connected to the journal, separated by a colon, for a
  service to compare with its own streams before it upgrades to the native protocol.

## Goals / Non-Goals

**Goals:** structured records in the journal where that works; no difference for a driver
where it does not.

**Non-Goals:** changing the output without the feature; a choice of the output in the public
API; a syslog identifier other than the name of the executable.

## Decisions

- **`tracing-journald`** is the layer of the Tokio project for the native protocol. Its
  `layer()` sends an empty datagram to `/run/systemd/journal/socket` and fails if nobody
  listens, which is the check this change needs. Alternative: writing the protocol by hand.
  Rejected: it is a datagram format with size limits and a memfd fallback.
- **The stream is compared before the socket is used.** Device and inode of standard output
  and of standard error are compared with `JOURNAL_STREAM`. Without it, a driver started by
  a script that redirects its output to a file would log into the journal and leave the file
  empty. The comparison uses `std::os::fd` and `fstat` through `File::metadata`; no unsafe
  code. On a system that is not Unix the answer is no.
- **Fallback, not failure.** If the stream is not the process's, or the socket does not
  answer, the output is the existing one. A driver cannot know whether its sandbox lets it
  reach the socket.
- **Priorities as in the prefixed lines** (`PriorityMappings`): the default of the crate
  would log info as notice (5), so the same driver would have other priorities with the
  feature than without.
- **The level** stays the `reload` layer under the output, so `LogHandle` works unchanged.
- **Not a default feature**: it adds a dependency that only helps under systemd.

## Failure-Mode Analysis

| Failure | Behaviour |
|---|---|
| `JOURNAL_STREAM` is not two numbers | Not the journal stream: prefixed lines, as today for any non-empty value. |
| The socket of the journal is missing or refuses | Prefixed lines. |
| The journal stops while the driver runs | The layer drops the records it cannot send; it never blocks or fails the driver. |
| The feature is enabled on macOS or Windows | The comparison says no or the socket is missing: terminal lines. |

## Risks / Trade-offs

- [The native path cannot be tested where the tests run: it needs systemd] → The decision
  (which output) is unit-tested; the path itself has to be tried on a Linux system and on a
  Remote. Stated in the pull request.
- [Fields get the prefix `F_` in the journal, the default of the crate] → Kept: it avoids
  clashes with the fields of the journal itself.

## Migration Plan

Additive. A driver enables the feature in its `Cargo.toml`.

## Open Questions

Whether a driver in the sandbox of the Remote can reach `/run/systemd/journal/socket`. It
does not block: the fallback covers it.
