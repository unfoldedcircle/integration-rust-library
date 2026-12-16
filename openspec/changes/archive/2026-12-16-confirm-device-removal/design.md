# Design

## Context

Current State Analysis at commit `3adc87b` (`main`): `crates/ucr-integration/src/setup/devices/runner.rs`
`device` skips the device page when one device can be chosen (`1 => devices.remove(0)`), for every
action.

## Goals / Non-Goals

**Goals:** a removal is never one click.

**Non-Goals:** a confirmation page of its own with new texts; the rest of the menu, which a
redesign of the standard flow changes.

## Decisions

- **The device page confirms the removal,** as it already does with two or more devices: no new
  page or texts.

## Risks / Trade-offs

- [A dropdown with one item reads oddly] → its title is "Remove a device", which says what Next
  does.
