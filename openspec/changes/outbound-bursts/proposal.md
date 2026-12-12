# Proposal

## Why

The engine queues every message for a Remote separately, without waiting, and closes the
connection when its queue of 256 messages is full. One event can produce more messages than
that by itself: the end of standby after 300 subscribed entities changed, or a device with 300
subscribed entities that becomes unreachable. Each closes the connection of a Remote that reads
normally, without a close frame and without delivering a single event. This was reproduced;
with 200 entities both work.

Issue #24 asks for a setting for the queue size. A setting moves the limit to the driver author,
who cannot know how many entities a user will have.

## What Changes

- The engine collects the messages of one step for each connection and queues them as one item.
  The bound of 256 then counts the steps a Remote has not read yet, not messages. What one step
  sends is bounded by the number of entities of the driver.
- A close is queued after the messages of the same step, in order.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `websocket-server`: the bound counts the events sent to a Remote, not the messages.

## Impact

- Code: `engine/mod.rs`, `transport.rs`.
- No public API change, no new crates, no change on the wire.
