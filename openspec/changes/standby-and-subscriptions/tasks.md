## 1. The core

- [ ] 1.1 `engine/core.rs`: one function ends standby, called by `exit_standby`, and by `connect` and requests of a Remote in standby; unit tests
- [ ] 1.2 `engine/core.rs`: `subscribe_events` sends the state of newly subscribed entities, or marks them missed in standby; unit tests
- [ ] 1.3 `engine/core.rs`: entity states and changes leave out unsupported types; a sensor's unit goes with its value; unit tests

## 2. Tests and changelog

- [ ] 2.1 `tests/`: a request ends standby; subscribing sends the state; `CHANGELOG.md`
