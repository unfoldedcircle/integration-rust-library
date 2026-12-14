# Proposal

## Why

Points of issue #32: driver mistakes the library can catch where they are made, instead of on
the Remote.

- The driver metadata had only some checks: the lengths the Integration API states and the
  `date` format of `release_date` were not checked.
- IR emitter ports and voice assistant options were not checked, although the API states their
  rules (`EmitterPort`; channels, sample rates and profile names).
- Simple command names over 20 characters were refused. The API states 20, but the Remote does
  not check it, drivers use longer names (the Denon driver has 162 of 21 to 51 characters), and
  users have them in activities and pages. The maintainers set a hard limit of 60 instead, to
  be added to the API; 21 to 60 is taken with a warning.
- An idle connection was closed at the next ping after the timeout, up to one interval late.
- A setup number that is not finite became 0, also when 0 is outside the field's range.
- A restored backup could store a device with an empty id.

## What Changes

- `bind` rejects metadata over the API's lengths and a release date that is not `YYYY-MM-DD`.
- IR emitter port ids 1 to 32 and names 1 to 50 characters; voice audio 1 or 2 channels and the
  API's sample rates; voice profile names 1 to 50 characters.
- Simple command names up to 60 characters, with one warning per entity for names over 20.
- The idle close comes when the timeout is over.
- A setup number that cannot be sent is the nearest limit when 0 is out of the range.
- A backup with a device without an id is refused, with a message in all languages.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `entity-kinds`, `driver-information`, `websocket-server`, `driver-setup`, `device-setup`.

## Impact

- Public API: no new items; more definitions and metadata are refused, with errors that name
  the field. No new crates.
