## 1. The lane

- [ ] 1.1 `entity/worker.rs`: registrations with a number, jobs carry it; the lane takes registrations and removals while a handler runs and forgets cancelled handlers at once; unit tests for a duplicate number, a re-added id, a handler that registers more than the control queue holds
- [ ] 1.2 `entity/handle.rs`, `engine/mod.rs`: the engine stores the number and cancels the registration of a rejected add; the add cancels only if dropped before the engine got it; dispatch moves the job; separate log texts for a full and a closed connection queue; `CommandHandler` documentation on entities of one device

## 2. The device handle

- [ ] 2.1 `device.rs`: `add_*` returns `UnknownDevice` and `set_connection` does nothing once the `wanted` channel is closed

## 3. Tests and changelog

- [ ] 3.1 `tests/`: a duplicate add on a device, a handler that adds 20 entities to its device, remove and add with waiting commands, an old device handle after remove and add; `CHANGELOG.md`
