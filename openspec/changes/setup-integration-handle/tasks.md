## 1. The handle in the context

- [ ] 1.1 `src/integration.rs`: a crate-internal constructor of `IntegrationHandle` and access to its sender; `src/setup/mod.rs`: `SetupContext` holds the handle, `SetupContext::integration`; `src/engine/mod.rs`: build the handle when a flow starts; unit tests adapted
- [ ] 1.2 `tests/setup.rs`: a flow adds an entity; `CHANGELOG.md`
