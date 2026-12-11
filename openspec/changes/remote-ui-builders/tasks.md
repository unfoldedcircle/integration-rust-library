# Tasks

## 1. Builders and checks

- [x] 1.1 `src/entity/ui.rs`: the types with rustdoc and a doctest, the check, unit tests for the JSON and every check
- [x] 1.2 `src/entity/mod.rs`: `EntityKind::validate`; `src/entity/handle.rs`: called when an entity is added or redefined
- [x] 1.3 `src/entity/remote.rs`: the two setters take the typed values; `Remote` implements the check

## 2. Tests and documentation

- [x] 2.1 `tests/kinds.rs`: a remote entity with buttons and pages, refused and accepted
- [x] 2.2 `README.md` and `CHANGELOG.md`

## 3. Gates

- [x] 3.1 Run the verification lines of `openspec/config.yaml` and `openspec validate --changes --strict`; all pass

## Workflow follow-up

- Archive the change after its pull request has merged to `main`.
