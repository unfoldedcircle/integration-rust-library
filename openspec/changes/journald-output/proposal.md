# Proposal

## Why

For a driver that systemd runs, `logging::init` writes lines to standard output with the
priority in front (`<3>`). That is all a line can carry: the fields of a record and of its
spans become text, and a message of several lines keeps its priority on the first line only
(reported in issue #24). The journal has a protocol of its own that carries the priority,
the message with its line breaks, and each field as a field that `journalctl` can filter by.

## What Changes

- New optional feature `journald` (not a default feature), with the crate `tracing-journald`
  (MIT, by the Tokio project, the maintainers of `tracing`).
- With the feature, `logging::init` and `init_with_level` send records to the journal over
  its socket when the standard output or standard error of the process is the stream that
  systemd connected to the journal, and the journal answers. Otherwise the output is as
  before: lines with a priority prefix under systemd, lines for a terminal elsewhere.
- The priorities are the same in both forms: 3 for errors, 4 for warnings, 6 for info, 7 for
  debug and trace.

Not in this change: how a `JOURNAL_STREAM` that does not belong to the process is treated
without the feature, and a filter per log target (both in issue #24).

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `logging`: records can go to the journal directly.

## Impact

- New dependency `tracing-journald` 0.3 (MIT), optional, behind the feature `journald`. It
  adds `libc`, which is in the dependency tree already.
- Integration API: none. Additive: without the feature nothing changes.
- Whether the sandbox of a driver on the Remote can reach the socket of the journal is not
  known. If it cannot, the output is the prefixed lines, as today.
