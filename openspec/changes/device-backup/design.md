# Design

## Context

Current State Analysis, measured at commit `16395e6` (`main`), paths relative to
`crates/ucr-integration/`:

- `DeviceSetupFlow::menu` (`src/setup/devices.rs:226`) builds the actions `configure`, `add`,
  `remove` and `reset` (`:198`, `:246`) and matches them (`:265`). With no device only `add`.
- `DeviceStore` (`src/config/devices.rs`) changes its list only through `change`
  (`:219`), which writes the file first and then tells the followers; `add_or_update`,
  `remove` and `clear` (`:214`) use it. There is no way to set the whole list.
- `SetupContext::ask_again` (`src/setup/mod.rs:226`) shows a page again with an error.
- Message tracing replaces the values of `textarea` fields of a page and every value of
  `input_values` (`src/protocol/trace.rs:23`, `:27`).
- The Remote's messages are limited to 256 KiB (`src/integration.rs:105`).
- 481 tests with the default features.

The Kodi driver (Python, community) has the action `backup_restore` in its menu. Its page
has one `textarea` field `config` with the device list as compact JSON; what comes back
replaces the list. It skips entries it cannot read, with a warning.

## Goals / Non-Goals

**Goals:** a user can copy the configured devices and paste them back, on the same or
another Remote; a mistake in the pasted text never loses the configured devices.

**Non-Goals:** a restore as part of the first setup; values other than the device list;
encryption.

## Decisions

### One page for both, as the Kodi driver

The page shows the current list; confirming it unchanged is a backup, confirming another
list is a restore. Two actions (backup, restore) would mean two pages for the same field.
The field ids follow the Kodi driver, so a user who knows one knows the other.

The JSON is pretty-printed: a user who edits a backup by hand, to drop one device, can read
it. The comparison for "unchanged" is on the parsed list, not on the text, so a change of
white space alone changes nothing.

### Refuse, don't skip

The Kodi driver skips an entry it cannot read. A user who pastes a backup expects all its
devices; a skipped device is found missing only later, after the old list is gone. The
library refuses the whole text and shows the page again with the text, so the user can fix
it. The error names the line and column where the JSON could not be read, which needs no
secret of the text.

An id twice is refused too: `DeviceStore` keeps one device per id, and keeping one of two
would again lose a device without telling.

### `DeviceStore::replace`

```rust
impl<D: DeviceConfig> DeviceStore<D> {
    /// Replaces all devices with `devices`, in their order.
    ///
    /// # Errors
    ///
    /// [`ConfigError`] if the file cannot be written. The list is then as it was.
    pub async fn replace(&self, devices: Vec<D>) -> Result<(), ConfigError>;
}
```

It goes through `change`, so the file is written before the followers learn of it, and an
unchanged list writes nothing. Devices with the same id: the first is kept, as `open` does
with a file; the flow refuses them before.

### Not in the first setup

The first setup starts by emptying the list and asks for an address. Offering a restore there
would add a choice to the first page of every driver. A user who reinstalls a driver sets up
one device, then restores in the reconfiguration. If that proves clumsy, a later change can
add it to the address page.

## Risks / Trade-offs

The change writes files to the config directory, so a Failure Mode Analysis:

- [The pasted text is not JSON, or not the driver's device type] → refused with the page
  again; nothing written.
- [The text is valid but holds devices of an older version of the driver] → read as the
  driver reads its file: fields with `#[serde(default)]` are filled in.
- [The file cannot be written] → the setup fails with the error `not_stored` as for every
  other action; the list stays as it was (`change` writes first).
- [The setup is aborted while the page is shown] → `ask` returns aborted; nothing written.
- [The backup is larger than 256 KiB] → the Remote's message is refused by the transport and
  the setup is not answered; a driver with such devices raises `max_message_size`. Not
  expected for a list of devices.
- [Secrets in the log] → the trace hides textarea values and `input_values`; the error
  message holds the position only.

## Migration Plan

Additive; no migration. Verification: unit tests of `DeviceStore::replace`, end-to-end tests
in `tests/device_setup.rs` with the Remote simulator, built with the default features.

## Open Questions

None.
