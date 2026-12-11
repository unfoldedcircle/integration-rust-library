# Tasks

Group 1 comes first; the tasks of group 2 touch disjoint files and depend on 1.

## 1. Shared parts

- [x] 1.1 `src/entity/params.rs`: the parameter helper with unit tests for every accessor: present, absent, wrong type, out of range, whole floats for integers
- [x] 1.2 `src/entity/mod.rs`: `NoCommands` with rustdoc and a unit test that it is a handler for a kind without commands

## 2. Kinds (each: rustdoc with a doctest; unit tests for the definition JSON, every update and every command including invalid parameters)

- [x] 2.1 `src/entity/light.rs`
- [x] 2.2 `src/entity/sensor.rs`
- [x] 2.3 `src/entity/cover.rs`
- [x] 2.4 `src/entity/climate.rs`
- [x] 2.5 `src/entity/select.rs`
- [x] 2.6 `src/entity/number.rs`

## 3. End-to-end test, documentation, gates

- [x] 3.1 `crates/ucr-integration/tests/kinds.rs`: a light and a sensor through the simulator: definition, a command with parameters, invalid parameters (400), a command for the sensor (501)
- [x] 3.2 `CHANGELOG.md` entry; README list updated
- [x] 3.3 Run the verification lines of `openspec/config.yaml` and `openspec validate --changes --strict`; all pass

## Workflow follow-up

- Archive the change after its pull request has merged to `main`.
