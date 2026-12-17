# Design

## Context

`Runner::device` (`crates/ucr-integration/src/setup/devices/runner.rs:321`) builds the device page:
a dropdown `uc.device` of the configured devices, labeled `format!("{} ({})", name, id)`, which
selects the first item (`DropdownField` in `setup/form.rs`). The page is skipped with one device to
choose from, except for `remove`.

## Goals / Non-Goals

**Goals:** the user sees which configured device needs attention, and why, where a device is
chosen; an own action for a device starts on that device.

**Non-Goals:** a free hint per device, such as the manufacturer and model, which #166 names as a
more general variant: left for later. Marks in the menu, which lists actions, not devices.

## Decisions

- **On `DeviceSetup`, not on `DeviceConfig` as the issue proposed.** The state is often what the
  driver knows while it runs, such as a TV that rejected its key, and does not belong in the stored
  record. A method of the setup reads both; a driver that keeps a flag in the record reads it there.
  Decided by the maintainers.
- **The label `! <name> (<id>): <reason>`, built per language of the reason.** Name and id are not
  translated, the reason is a `Text`, so the label has the languages of the reason
  (`Text::map`). `!` is the mark of the Python driver, a plain ASCII character. An empty
  reason counts as none.
- **Preselected for an own action for a device only.** Such an action, as "pair again", is what a
  marked device needs; `configure` and `remove` keep the first device selected.
- **Without I/O:** it is called while the page is built, as `settings_form`.

## Risks / Trade-offs

- With one device to choose from the page is skipped, so the mark is not seen there. The flow does
  not show the page only for the mark: the action applies to that device anyway.
