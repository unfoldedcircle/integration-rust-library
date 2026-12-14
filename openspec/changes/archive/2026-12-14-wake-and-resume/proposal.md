# Proposal

## Why

Two bugs from the review comments on #18, found in the device tests of two drivers:

- Each session starts with two wakes of a device. A Remote sends `subscribe_events` before
  `connect`. The subscription wakes the device, and the `connect` wakes it again a few
  milliseconds later. A driver then reads its device twice, or connects twice.
- A player that resumes where it paused shows the wrong position. A driver without device times
  reports `PAUSED` at 130 s, and the library adds the time. When the driver reports `PLAYING` at
  130 s, the position is the same and gets no new time. The Remote counts from the pause and
  shows 130 s plus the length of the pause. The stale time is one the library added, not a value
  of the driver.

## What Changes

- The first `connect` of a session is no second wake. A later `connect` still wakes the devices
  the Remote uses.
- A position without a time gets the time of receipt also when the update changes `state`.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `device-lifecycle`, `media-player`.

## Impact

- No public API change. No new crates.
