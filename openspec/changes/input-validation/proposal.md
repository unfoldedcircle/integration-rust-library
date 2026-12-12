# Proposal

## Why

Issue #32 lists values that the library takes without a check and that fail late, silently or for
the user:

- A heartbeat interval of zero panics in every connection task, after the engine got the
  connection, so the session is never removed; a huge one overflows. The largest message size
  and the command timeout can be zero.
- A number that is not finite becomes `null` in JSON: a NaN limit of a number entity means "no
  limit", a NaN value means "no value".
- Only the remote and the web view entity check their options; the documented ranges of steps,
  decimals and simple command names are not checked.
- An empty version of the metadata gives `"version": ""` and an empty mDNS `ver`; language keys
  are not checked.
- A number setting field saturates or turns NaN into 0 silently; a confirmation image over the
  documented 32768 characters is sent anyway.
- A TXT value over 255 bytes stops the whole mDNS advertisement.

Issue #24 notes that `driver_version.name` carries the driver id. The other libraries send the
name of the driver, and the maintainer confirmed that a Remote shows a name.

## What Changes

- `bind` rejects unusable heartbeat, message size and command timeout settings, an empty version
  and invalid language keys (`Error::InvalidSetting`, `Error::InvalidMetadata`).
- A connection task tells the engine that it ended from a drop guard, also when it panics.
- Entity kinds check the documented option rules when an entity is added or redefined; numbers
  that are not finite are rejected in definitions and left out of updates with a warning.
- Setup pages and mDNS records are sent even with values they cannot carry: such a value is left
  out, limited or cut, with a warning, so that a setup or an advertisement does not fail for the
  user.
- `driver_version.name` is the English name of the driver, or else the name in another language.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `websocket-server`: settings are checked at `bind`; a connection that ends unexpectedly is
  forgotten.
- `driver-information`: the name in `driver_version`; metadata is checked at `bind`.
- `entity-kinds`: documented option rules; non-finite attributes are left out.
- `driver-setup`: setup pages tolerate values they cannot carry.
- `mdns-advertisement`: long TXT values are cut.

## Impact

- Public API: a new `Error::InvalidSetting` variant (the enum is `#[non_exhaustive]`). Drivers
  whose settings or definitions break the rules fail at `bind` or at add instead of later.
- On the wire: `driver_version.name` carries the driver name instead of the driver id.
- No new crates.
