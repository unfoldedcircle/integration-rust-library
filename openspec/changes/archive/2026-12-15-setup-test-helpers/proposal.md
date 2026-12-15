# Proposal

## Why

A driver's part of the standard setup flow is `discover`, `pair`, `action` and the settings
pages. The settings pages are plain functions and easy to test, but `pair` and `action` need a
`SetupUi` and `discover` a `Search`, which only a running setup could create. A whole setup could
be tested with the `RemoteSimulator`, but only with hand-written JSON for every page, as the
library's own tests do. The maintainer chose both levels: a scripted setup without a Remote, and a
setup session of the simulator.

## What Changes

- New cargo feature `testing` of `ucr-integration`, for the dev-dependencies of a driver:
  `setup::SetupScript` answers the pages a flow shows from a script, by page id or English
  title, and records them (`ShownPage`). It gives a `SetupUi`, a `Search` and a `SetupContext`.
  A page the script does not expect panics, so the test fails there.
- `ucr-integration-testing`: `RemoteSimulator::start_setup` returns a `SetupSession` with
  `next`, `expect_page`, `expect_result`, `answer`, `confirm`, `decline` and `abort`;
  `SetupPage`, `SetupStep`, `SetupResult`.
- Docs: rustdoc, the README of both crates, CHANGELOG.

## Capabilities

### New Capabilities

- `setup-testing`: testing a setup without a Remote, and running one with the simulator.

### Modified Capabilities

None.

## Impact

- No Integration API change, no new dependencies.
- Without the feature `testing`, the library is unchanged.
