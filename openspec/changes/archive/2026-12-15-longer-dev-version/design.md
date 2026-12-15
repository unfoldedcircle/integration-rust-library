# Design

## Context

Current State Analysis at commit `79e1963` (`main`), paths relative to `crates/ucr-integration/`:

- `DriverMetadata::check` (`src/metadata.rs`) refuses a version over 20 characters, the
  `maxLength` of the driver metadata in the AsyncAPI spec.
- The Remote checks that length for the `driver.json` of an install archive only.

## Goals / Non-Goals

**Goals:** a local build with a `git describe` version starts; an archive with a too long version
is caught before it reaches the Remote.

**Non-Goals:** changing the limit of the install archive.

## Decisions

- **40 characters at `bind`, a warning over 20.** 40 is the length of other version fields in the
  Core API, and leaves room for a tag, the commit count, the hash and `-dirty`. Alternatives: 64
  (no other field uses it), no limit (a version is shown in the UI and should stay short).
- **The archive limit is checked where the archive is made**, in the template's `package.sh`.

## Risks / Trade-offs

- [A driver with a long version is installed by hand from a `driver.json` it wrote itself] → the
  warning at `bind` and the docs name the 20 characters.
