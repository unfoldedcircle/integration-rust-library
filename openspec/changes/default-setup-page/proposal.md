# Proposal

## Why

The Remote starts the setup flow of a driver only if the metadata of the driver has a first
setup page (`setup_data_schema`). A driver with a setup flow but without that page is added at
once, and its flow never runs. The examples `devices` and others fell into this.

The Remote also keeps the first page and reads it again only when the version of the driver
changes, so the first page should be a static page that says what the driver does.

## What Changes

- A driver with a setup flow and without a first page gets a page of the library: a title and
  a note that says how to start the setup, in every language of the library's catalog.
- The rustdoc of `DriverMetadata::with_setup_form` and `IntegrationBuilder::setup` says that
  the first page should be static, and why.
- The examples get a port of their own (9091 to 9100), so that several can be configured on one
  Remote, and a first page that says what the example does. The example `setup` asks for the
  address in its flow instead of on the first page.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `driver-information`: a driver with a setup flow always reports a first setup page.

## Impact

- Integration API: `get_driver_metadata` / `driver_metadata` and `driver.json`, field
  `setup_data_schema`. No version dependency.
- New catalog keys `setup.start.title` and `setup.start.text` in all locales of the library.
- No new dependencies. No change of the public API.
