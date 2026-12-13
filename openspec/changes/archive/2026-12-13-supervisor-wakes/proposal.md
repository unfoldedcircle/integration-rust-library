# Proposal

## Why

Issue #18 lists rough edges of the wake signal and the supervisor (#35):

- A wake that comes after the delay of the supervisor ended while no Remote used the device
  (the Remote slept through it) does not start the delays over, so the next failure waits up
  to the maximum again. The docs promise that a wake starts them over.
- The engine tells the driver that a device is wanted and that a Remote woke it in two steps.
  Code on another thread can see the device wanted without the wake: the supervisor then
  takes the wake for a new one right after it connected.
- A `connect` event from a Remote that already uses the device is no wake. While the
  supervisor waits up to 30 seconds, the Remote's request to connect does nothing.
- The engine copies the id of each used device on every input.
- The docs do not say that a wake does not interrupt an attempt that runs, nor how to wait for
  a change and a wake with one `Wanted`.
- `Supervisor::backoff` takes an initial delay of zero, which makes every delay zero: a device
  that fails at once is tried in a tight loop. And a delay starts when an attempt ends, so a
  connect that timed out after 10 s also waits the full delay afterwards.

## What Changes

- The supervisor starts the delays over when the wakes moved since its last attempt.
- One engine effect sets whether a device is wanted and counts its wake, in one change.
- A `connect` event is a wake of every device the Remote uses.
- The id of a used device is copied only when the Remote starts to use it.
- At least 50 ms between the end of an attempt and the start of the next, on every path;
  `backoff` takes an initial delay below 50 ms as 50 ms.
- A delay counts from the start of an attempt that never connected (from the end of a
  connection that was up).
- Docs of the supervisor, `Link::woken`, `Wanted` and `Wanted::woken`.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `device-lifecycle`: `connect` is a wake.
- `connection-supervisor`: a wake while no attempt runs starts the delays over, also after the
  delay ended; delays count from the start of an attempt; a least gap between attempts.

## Impact

- Integration API: no new messages.
- No new crates, no public API change.
- A driver's connect function sees `Link::woken` also for a `connect` of a Remote that uses
  the device; the docs say to read the state of the device again then, which does no harm.
