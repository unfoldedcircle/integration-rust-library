# Design

## Context

Current State Analysis, measured at commit `16395e6` (`main`):

- The repository has examples (`crates/ucr-integration/examples/`, 11 drivers) that run with
  `cargo run --example`, but nothing a developer starts a project of their own from.
- `DriverMetadata::from_json` (`crates/ucr-integration/src/metadata.rs:103`) reads
  `driver.json`; `with_version` sets the version from the crate.
- The Remote installs a custom driver from a `.tar.gz` of at most 100 MB with `driver.json`
  in its root and a statically linked aarch64 executable `bin/driver`; `config/` and `data/`
  are created on install; a custom icon is named `custom:<file>` and lies in the root
  (core-api `doc/integration-driver/driver-installation.md`).
- The Home Assistant driver builds with the Remote's Buildroot toolchain for
  `aarch64-unknown-linux-gnu`; that toolchain runs on x86_64 Linux only.
- CI pins every action to a commit SHA (`.github/workflows/`).

## Goals / Non-Goals

**Goals:** `cargo generate`, `cargo run`, `./package.sh`, upload: four steps to a driver on
the Remote, on macOS and Linux; the template keeps working as the library changes.

**Non-Goals:** a template per kind of driver (the examples show those); signing; uploading
to the Remote from the script.

## Decisions

### cross with musl

Chosen by the maintainer. `aarch64-unknown-linux-musl` is static by default, and cross runs
its linker in Docker on any host with Docker. The Buildroot toolchain (x86_64 Linux only) and
cargo-zigbuild (needs zig) were the alternatives.

### One driver.json

The binary embeds `driver.json` (`include_str!`), and the archive carries it: one file for
the metadata. Its `version` stays empty in the source; the binary sets it from `Cargo.toml`
and `package.sh` writes it into the archived copy, so a version lives only in `Cargo.toml`.

### The script is POSIX sh

`package.sh` needs `sed` and `tar` and nothing else, on macOS and Linux and in GitHub Actions.
It reads `driver_id`, a custom icon and the version with `sed`, which works for the layout the
template writes; a developer who reformats `driver.json` keeps one field per line.

### The workflow is copied as it is

GitHub expressions `${{ … }}` look like the placeholders of cargo-generate, so the workflow is
in the template's `exclude` list and is not rendered. It does not need the project name.

### Checked on a schedule against the library on main

The generated `Cargo.toml` depends on the library by its git URL. The workflow adds a
`[patch]` that points it to the checkout, builds with clippy, and runs `package.sh`. It
compiles cargo-generate and cross and builds in Docker, several minutes, so it runs weekly
and on demand, not on pull requests (decided by the maintainer). A breaking change is found
after its merge, by the next run.

### What the local test found

Generating, building and packing were tested on macOS (Apple silicon) with cross 0.2.5 and
Docker: the archive has `driver.json` with the crate version and a 4.9 MB statically linked,
stripped aarch64 `bin/driver`. Two things are needed there and are in the README: the
x86_64 Linux toolchain installed with `--force-non-host`, and
`CROSS_CONTAINER_OPTS="--platform linux/amd64"`, since the images of cross 0.2.5 are amd64
only. In the workflow, cross mounts the patched crate of the library but not its workspace, whose
manifest the crate inherits from; the job mounts the checkout at its own path.

## Risks / Trade-offs

- [The archive exceeds 100 MB] → not expected: a release build with LTO and `strip` is a few
  MB.
- [musl's allocator is slower than glibc's] → irrelevant for a driver's load.
- [cross changes its images] → the workflow installs cross with `--locked`; the weekly run catches a
  breakage.
- [The `sed` reads miss a reformatted `driver.json`] → the README says to keep one field per
  line; the Remote refuses an archive without `driver.json` fields, so the error is visible.

## Migration Plan

New files only. Verification: the weekly workflow generates, builds and packs the template; locally the same
with cargo-generate, cross and Docker, and the archive listed.

## Open Questions

None.
