# Proposal

## Why

A new driver starts with the same files every time: a crate that depends on the library,
`driver.json` with the metadata the Remote shows, a `main` that starts the integration, and a
way to build the archive that installs the driver on the Remote. That archive has a fixed
layout and needs a statically linked aarch64 binary, which takes some searching to get right
(plan of the library, feature suggestion 9).

## What Changes

- `template/`: a cargo-generate template. `cargo generate --git <this repository> template`
  asks for the project name, the name of the driver and the developer, and writes a driver
  that runs: `Cargo.toml`, `driver.json`, `src/main.rs` with one switch entity, a README.
- `template/package.sh`: builds the static binary for `aarch64-unknown-linux-musl` with
  cross (Docker) and packs `target/dist/<driver_id>-<version>-aarch64.tar.gz` in the layout of
  the Remote: `driver.json` with the version of `Cargo.toml`, `bin/driver`, and a custom
  icon if `driver.json` names one.
- `template/.github/workflows/build.yml`: checks, builds and packs on every push, and attaches
  the archive to a release for a tag `v*`.
- A workflow of this repository generates a driver from the template, builds it against the
  library on `main`, and packs it, once a week and on demand, so that the template does not
  break unnoticed. It takes several minutes and does not run on pull requests.
- The workspace excludes `template/`.

## Capabilities

### New Capabilities

- `driver-template`: a new driver generated from a template, and the archive for the Remote.

### Modified Capabilities

None.

## Impact

- Integration API: none. The archive follows "Custom driver installation on the Remote"
  of core-api (firmware 1.9.0 and newer).
- No new crates in the library. Tools for the developer, not dependencies: cargo-generate
  (MIT OR Apache-2.0), cross (MIT OR Apache-2.0) and Docker. CI installs cargo-generate and
  cross with `cargo install --locked`.
