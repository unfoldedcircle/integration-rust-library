# Proposal

## Why

The web configurator of a Remote can miss a setup page that the driver sends right after the
user's answer: the setup then hangs on the old page. A driver of the community waits 100 ms
before each page for this reason; a driver that uses the library cannot. The web configurator
is fixed in the release with core 0.88.2 and firmware 2.15.0, so only older Remotes need the
wait.

## What Changes

- The engine stores the `core` and `os` versions the Remote reports in its `version` answer.
- For a Remote with core older than 0.88.2 and firmware older than 2.15.0, or one that did not
  report them, a setup flow waits until 100 ms have passed since the user's last answer (or the
  start of the setup) before it sends a page. Newer Remotes get the page at once.
- A suffix of a version, such as `-bt` in `0.88.2-bt`, is ignored in the comparison.
- `RemoteSimulatorBuilder::core_version` and `os_version`; the simulator reports core `0.88.2`
  and firmware `2.15.0` by default instead of `2.9.0` for both.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `driver-setup`: pages wait after an answer for a Remote that needs it.

## Impact

- Integration API: no new messages; `core` and `os` of `version` are read.
- No new crates. No public API change in `ucr-integration`; the simulator gets two setters
  and new default versions.
- A setup with an older Remote is up to 100 ms slower per page.
