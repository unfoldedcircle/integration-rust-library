## 1. Batches

- [ ] 1.1 `engine/mod.rs`: `Links` collects the `Outbound`s of a step per connection and queues them as one batch at the end of the step; unit tests for a batch larger than the queue and for a stalled Remote
- [ ] 1.2 `transport.rs`: the writer writes the messages of a batch in order and stops at a close

## 2. Tests and changelog

- [ ] 2.1 `tests/`: the end of standby with 300 changed entities and a device with 300 entities that becomes unreachable reach a reading Remote; `CHANGELOG.md`
