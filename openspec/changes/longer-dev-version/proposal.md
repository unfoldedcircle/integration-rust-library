# Proposal

## Why

A driver whose version has more than 20 characters stopped at `bind`. A local build that takes
its version from `git describe`, such as `0.0.4-pre04-31-g7e804a1-dirty` (29 characters), never
started (feedback in #32). The 20 characters are the limit of the `driver.json` in an install
archive, which the Remote checks when it installs a driver. A driver that runs on its own and
sends its version over the WebSocket API is not checked against it.

## What Changes

- `bind` accepts a version of up to 40 characters, as other versions in the Core API, and logs a warning for one over 20.
- The docs of `DriverMetadata::new` and `with_version`, the porting guide and the template's
  README name both limits.
- The template's `package.sh` refuses to pack an archive with a version over 20 characters.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `driver-information`: the length of the version.

## Impact

- No Integration API change, no new dependencies, no change of signatures.
