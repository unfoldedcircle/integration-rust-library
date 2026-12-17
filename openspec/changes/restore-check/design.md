# Design

## Context

`Runner::restore` (`crates/ucr-integration/src/setup/devices/runner.rs:746`) reads the pasted text
as `Vec<S::Device>`, refuses it with a text of the catalog for the library's checks, finishes
without a change when it equals the configured devices, and otherwise sets
`Change::Replace(devices)`. `Runner::settings` (`runner.rs:675`) shows how a driver method that
can refuse input is called: through `unless_aborted`, with an `InvalidInput` error shown on the
same page.

## Goals / Non-Goals

**Goals:** a driver refuses a backup before anything is replaced, with its own message on the
restore page.

**Non-Goals:** changing the devices of the backup, such as a migration (the store reads a backup
as it reads its file, with `#[serde(default)]`), or checks of the backup page.

## Decisions

- **Async, and a `SetupError`, not `Result<(), String>` as the issue sketched.** As
  `apply_settings`: a check may need I/O, such as loading a certificate from a file; an
  `InvalidInput` error is shown on the same page with its message, a `Text` that can be
  translated; another error ends the setup; the call is dropped at an abort.
- **After the library's checks, and only for a backup that differs** from the configured devices:
  the driver gets a list of devices with ids that are not empty and given once, and a backup that
  changes nothing needs no check.
- **No value in the message.** The rustdoc asks the driver to name the device and the problem: a
  backup can hold credentials, as the library's own error names only the position.

## Risks / Trade-offs

- A driver that checks too strictly locks the user out of a restore. The restore page keeps the
  text, so the user can correct it.
