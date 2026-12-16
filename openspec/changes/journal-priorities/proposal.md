# Proposal

## Why

#160: the journal of the Remote does not store lines with priority 7 (debug). A driver whose
user turns on debug writes its debug lines with `<7>`, so they are missing from the log export,
and the debug choice of the setup doesn't help with a bug report. The fix in the runtime, a
journal namespace for drivers that stores the debug level, is a bigger change.

## What Changes

- Until the runtime has it, the journal priorities are one higher from info on: info is 5
  (notice), debug and trace 6 (informational). Error stays 3, warning 4.
- Both forms change alike: the lines with a prefix and the records sent with the feature
  `journald`.
- The code, the guide and the CHANGELOG mark it as a workaround for #160, to be reverted once
  the runtime stores priority 7 of drivers.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `logging`: the journal priorities of info, debug and trace.

## Impact

- A driver that filters the journal by priority sees info at 5 and debug at 6. The mapping is
  confirmed on a Remote 3 with firmware 2.14.0 (comment on #160): the export then has the debug
  lines, and info and debug lines are still told apart by priority.
