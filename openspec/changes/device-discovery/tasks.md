# Tasks

## 1. Discovery

- [ ] 1.1 `src/discovery/mod.rs`: query, service, events, browser, `find`, the provider trait and the fallback between providers; unit tests with a scripted provider
- [ ] 1.2 `src/discovery/avahi.rs`: `AvahiBrowse` and the parser of the tool's output with unit tests
- [ ] 1.3 `src/discovery/in_process.rs`: `InProcessMdns` (feature `mdns`)
- [ ] 1.4 `src/integration.rs`, `src/engine/mod.rs`, `src/setup/mod.rs`: `mdns_discovery`, `IntegrationHandle::discovery`, `SetupContext::discovery`

## 2. Tests and documentation

- [ ] 2.1 `tests/discovery.rs` with fixtures that stand in for `avahi-browse`; `tests/mdns.rs`: discovery in a real network (ignored by default)
- [ ] 2.2 `README.md`, `CHANGELOG.md`, ADR 0008 with its index entry

## 3. Gates

- [ ] 3.1 Run the verification lines of `openspec/config.yaml` and `openspec validate --changes --strict`; all pass

## Workflow follow-up

- Archive the change after its pull request has merged to `main`.
