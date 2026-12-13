# Proposal

## Why

Two gaps of the `Supervisor`, from issue #20:

- `SupervisorHandle::retry` is how a driver says "the device is back" or "I have new
  credentials". A retry while an attempt runs was dropped. If that attempt then fails with the
  old credentials, the supervisor waits for a wake although the driver has the new ones.
- When the device is not needed anymore, the supervisor gives the connect function a grace time
  (5 s) to close its connection. A function that never got connected has nothing to close, but
  the supervisor waited the grace time anyway, so a quick standby and wake waited for a connect
  that hangs.

## What Changes

- Retries are counted. A retry while an attempt runs makes the attempt after it at once, if one
  is needed.
- A connect function that has not called `Link::connected` is ended at once when the device is
  not needed anymore. The grace time applies to connections that are up.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `connection-supervisor`: the release ends a connect that is not up at once; a retry during an
  attempt counts.

## Impact

- Integration API: none. No new crates, no public API change.
- A connect function no longer sees `Link::released` before it called `Link::connected`; it is
  dropped instead, which closes what it opened.
