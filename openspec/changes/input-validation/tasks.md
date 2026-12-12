## 1. Settings and metadata

- [x] 1.1 `integration.rs`, `error.rs`: check heartbeat, message size and command timeout at `bind`, `Error::InvalidSetting`; unit test
- [x] 1.2 `transport.rs`: a drop guard sends `Disconnected`
- [x] 1.3 `metadata.rs`, `text.rs`: an empty version and invalid language keys fail at `bind`; `protocol/outgoing.rs`: the driver name in `driver_version`; unit tests

## 2. Entities

- [x] 2.1 `entity/rules.rs`: documented option rules and finite numbers; `validate` of climate, number, sensor, light and media player; non-finite attributes left out with a warning; unit tests

## 3. Setup pages and mDNS

- [x] 3.1 `setup/form.rs`: numbers and images a page cannot carry are left out or limited, with a warning; unit tests
- [x] 3.2 `mdns.rs`: long TXT values are cut; unit test

## 4. Tests and changelog

- [x] 4.1 `tests/`: entity rules end to end; driver name expectations; `CHANGELOG.md`
