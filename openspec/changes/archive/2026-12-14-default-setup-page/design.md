# Design

## Context

Current State Analysis at commit `199aae0` (`main`), paths relative to `crates/ucr-integration/`:

- `DriverMetadata::with_setup_form` (`src/metadata.rs`) stores the page as `setup_data_schema`;
  nothing adds one otherwise.
- `IntegrationBuilder::bind_in` (`src/integration.rs`) knows whether a setup flow is set
  (`self.setup`) before it shares the metadata with the engine.
- The Remote core starts a setup flow only with a first page (`setup_flow:
  settings_page.is_some()` in its integration setup actor).
- Of 10 examples, only `setup` gives a first page; all listen on port 9090.

## Goals / Non-Goals

**Goals:** a setup flow always runs; examples can be configured side by side.

**Non-Goals:** checking that a page the driver gives is static.

## Decisions

- **Add the page in `bind`,** where the setup flow and the metadata meet, not in
  `DriverMetadata`, which does not know about the flow. Alternative: refuse to bind. Rejected:
  a driver that works without an own page is better than one that does not start.
- **Texts from the catalog of the library** (`setup.start.*`), as every text of the library.
- **No log line:** the page is correct and complete; the rustdoc tells the author to give an
  own page.

## Risks / Trade-offs

- [A driver that relied on the Remote skipping its flow] → it would now run the flow. A driver
  that wants no setup has no flow, so none is known.

## Migration Plan

Verification: an end-to-end test with the Remote simulator (`tests/setup.rs`), the existing
metadata test for a driver without a flow (`tests/messages.rs`), all feature sets.
