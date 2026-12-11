# Tasks

Groups 1 and 2 touch disjoint files. Group 3 depends on 1, group 4 on 2 and 3, group 5 on 4.

## 1. Wire types and registry in the core (no I/O)

- [x] 1.1 `src/protocol/entity.rs`: `EntityDef` (serializable definition with a string entity type), the lenient `entity_command` payload, the subscribe and filter payloads; `src/protocol/outgoing.rs`: `available_entities`, `entity_states`, `entity_change`, `entity_available`, `entity_removed`, `result` ok; unit tests compare the JSON with the examples of the AsyncAPI specification
- [x] 1.2 `src/engine/core.rs`: the registry, per-session subscriptions and missed sets, the inputs for adding, redefining, removing and updating entities and for a finished command, the `Dispatch` effect; `get_available_entities`, `subscribe_events`, `unsubscribe_events`, `get_entity_states`, `entity_command`
- [x] 1.3 Unit tests, input → effects, one per scenario of the three capabilities that needs no handler: duplicate id; filter; unsupported types left out; `entity_available` and `entity_removed` gated on `webview` and held back in standby; update before a Remote connects; subscriptions per Remote, for all entities, for ids that do not exist; only changed attributes; nothing for the same value; initial attributes of a subscribed entity; states of subscribed entities; replay after standby and not after `get_entity_states`; command for an unknown entity (404), without id (400); `Dispatch` for a valid one; the response to a finished command for each `CommandError`

## 2. Entity kinds (no I/O)

- [x] 2.1 `src/entity/mod.rs`: `EntityKind` (sealed), `Entity<K>` with the common setters, `CommandError` with status and code; rustdoc with doctests; unit tests for the definition JSON and the error mapping
- [x] 2.2 `src/entity/switch.rs`, `src/entity/button.rs`, `src/entity/raw.rs`: the kinds with their features, states, updates and commands; rustdoc; unit tests: definition JSON, update → attributes, every command id parsed, unknown command id → `NotImplemented`

## 3. Workers and the engine task

- [x] 3.1 `src/entity/worker.rs`: the worker loop (parse, deadline, panic caught, result reported); unit tests with a channel in place of the engine: success, handler error, panic then next command, timeout then next command, order
- [x] 3.2 `src/engine/mod.rs`: the commands for adding (with reply and job queue), redefining, removing; applying `Dispatch` (`try_send`, 503 when full, 404 when the worker is gone); unit test for the full queue

## 4. Public handles

- [x] 4.1 `src/entity/handle.rs`: `EntityHandle<K>` (`update`, `redefine`, `remove`), `CommandHandler<K>` with the closure implementation; `src/integration.rs`: `add_entity`, `command_timeout`; `src/error.rs`: the new variants; re-exports in `src/lib.rs`; rustdoc with a compiled example on `add_entity`

## 5. End-to-end tests, example, documentation

- [x] 5.1 `crates/ucr-integration/tests/entities.rs`: the scenarios of `entity-registry` and `entity-state` through the simulator (two Remotes, standby, runtime add and remove)
- [x] 5.2 `crates/ucr-integration/tests/commands.rs`: every scenario of `entity-commands` (typed command reaches the handler, 404, 501, handler error, panic, deadline, order per entity, independence of entities, 503 when 32 wait)
- [x] 5.3 `crates/ucr-integration/examples/switch.rs`: a driver with a switch and a button that keep their state in memory; `README.md` example updated; `CHANGELOG.md` entries under `### Added`
- [x] 5.4 Run the verification lines of `openspec/config.yaml` and `openspec validate entity-registry --strict`; all pass

## Workflow follow-up

- Archive the change after its pull request has merged to `main`.
