# Tasks

## 1. Library

- [x] 1.1 `src/logging.rs`: `QUIET_TARGETS` with `mdns_sd` at info, added in `filter` unless `RUST_LOG` names the target; rustdoc of the module and of `init`
- [x] 1.2 Unit test: `mdns_sd` at most info at debug and after a change to trace; `RUST_LOG=info,mdns_sd=debug` wins
- [x] 1.3 The examples `minimal`, `setup` and `switch` use `logging::init()`, info by default, instead of forcing debug

## 2. Docs and gates

- [x] 2.1 `CHANGELOG.md`
- [x] 2.2 Gates
- [ ] 2.3 Manual run of the example `setup` on a Remote: no `mdns_sd` debug records

## Workflow follow-up

- Archive the change after its pull request has merged to `main`.
