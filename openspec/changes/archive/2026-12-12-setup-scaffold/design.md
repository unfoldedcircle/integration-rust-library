# Design

## Context

Current State Analysis, measured at commit `7021a33` (`feat/media-position`), paths relative
to `crates/ucr-integration/`:

- A setup flow is one asynchronous function with a `SetupContext` (`src/setup/mod.rs:123`):
  `ask`, `ask_again`, `confirm`, `values`, `reconfigure`, `language`, `discovery`.
- The engine cancels a token when a setup is aborted (`src/setup/mod.rs:242`,
  `src/engine/mod.rs:334`), but only the task that runs the flow sees it; the flow learns of
  an abort at its next question. A flow that has not returned 5 s after the abort is dropped
  (`src/setup/mod.rs:34`).
- A flow is given to the builder before `bind` creates the `IntegrationHandle`
  (`src/integration.rs:376`), so it cannot add devices or entities to the running driver.
- `ConfigStore<T>` (`src/config.rs:90`) reads and writes one value as a JSON file. It keeps
  nothing in memory and tells nobody about a change.
- 395 tests with the default features.

The setup flows of four drivers were compared (Apple TV, Denon AVR and Android TV in
Python, Philips Hue in TypeScript):

| | All four |
|---|---|
| States | init, configuration mode, discover, device choice, then pairing steps of the driver |
| Menu | field `choice` with the configured devices (id = device id, label = name and id), field `action` with `add`, `configure`, `remove`, `reset`; with no device only `add` |
| Address | a page with a text field `address`; empty means search |
| Found devices | a dropdown `choice`; nothing found is the error not found |
| Duplicates | when adding, found devices that are configured are left out; a configured address is an error |
| Store | `all`, `contains`, `get`, `add_or_update`, `remove`, `clear`, with callbacks for added and removed devices that the running driver registers |
| First setup and `reset` | the list is emptied first |

None has backup or restore. Three sleep a second before the first page, with a comment about
the web configurator; not taken over, see Open Questions.

Input from issue #22: no abort signal while a flow waits on something other than a question,
so a pairing can store its result after the abort.

## Goals / Non-Goals

**Goals:** a driver writes how a device is found and how it is paired; the running driver
learns of the result without the flow reaching into it; the pages keep the field ids
existing drivers use.

**Non-Goals:** backup and restore; migration of stored devices; pairing steps of any
protocol; a flow for drivers with one device that is not stored as a list.

## Decisions

### The store is the link between the setup and the running driver

`DeviceStore<D>` holds the list in memory and in a `ConfigStore<Vec<D>>`. The flow changes
the store, the driver follows it:

```rust
let devices = DeviceStore::<Tv>::open("devices.json").await?;
let integration = Integration::builder(metadata)
    .setup(DeviceSetupFlow::new(TvSetup, devices.clone()))
    .bind().await?;
let handle = integration.handle();
tokio::spawn(async move {
    let mut changes = devices.changes();
    while let Some(change) = changes.next().await {
        match change {
            DeviceChange::Added(tv) => { /* add the device, its entities, a supervisor */ }
            DeviceChange::Updated(tv) => { /* reconnect with the new settings */ }
            DeviceChange::Removed(tv) => { /* remove the device */ }
        }
    }
});
```

This is what the Python drivers do with `add_handler` and `remove_handler`, and it removes
the need for a flow to hold an `IntegrationHandle`.

**The changes are computed, not queued.** The store publishes the whole list in a watch
channel. `DeviceChanges` remembers the list its owner knows and `next` returns one
difference to the current list at a time: removed, then changed, then added. It starts
knowing nothing, so the first changes are the stored devices: the driver has one code path
for its start and for a setup. No queue can fill or lag, and a driver that reads late gets
the shortest way to the current list. `DeviceConfig` therefore requires `PartialEq`.

Alternative: callbacks as in Python. Rejected: they run inside the setup flow and cannot
wait. Alternative: a broadcast channel of events. Rejected: a slow reader loses events.

**Writes are serialized** by a mutex in the store and go to the file first; the list in
memory changes only after the file was written.

### The part of the driver

```rust
pub trait DeviceConfig: Serialize + DeserializeOwned + Clone + PartialEq + Send + Sync + 'static {
    fn id(&self) -> &str;
    fn name(&self) -> &str;
}

pub trait DeviceSetup: Send + Sync + 'static {
    type Device: DeviceConfig;
    type Found: Send + 'static;                       // what `discover` hands to `pair`
    const ASKS_ADDRESS: bool = true;                  // false: search without the address page
    const RECONFIGURES: bool = false;                 // true: the menu offers `configure`

    async fn discover(&self, ctx: &SetupContext, address: Option<&str>)
        -> Result<Vec<Candidate<Self::Found>>, SetupError>;
    async fn pair(&self, ctx: &mut SetupContext, found: Self::Found)
        -> Result<Self::Device, SetupError>;
    async fn reconfigure(&self, ctx: &mut SetupContext, device: Self::Device)
        -> Result<Self::Device, SetupError> { Err(SetupError::not_supported()) }
}
pub struct Candidate<T>;   // new(id, label, found)
```

`discover` gets the address the user entered, or `None` to search; it uses
`ctx.discovery()`. A `Candidate` carries the id the device will have, which is what the
duplicate check compares, a label for the dropdown, and the driver's own value for `pair`.
`pair` and `reconfigure` get the context and ask whatever they need (a PIN, a confirmation,
settings).

### The flow

| Step | Page | Then |
|---|---|---|
| Reconfiguration | "Configuration mode": `choice` (configured devices, label `name (id)`), `action` (`configure` first if offered, `add`, `remove`, `reset`; `add` only when the list is empty) | by action |
| First setup, `reset` | | empty the list, continue with the address |
| Address (if `ASKS_ADDRESS`) | "Setup mode": a note, `address` | `discover(Some(address))` or `discover(None)` |
| Found | none → error not found. One device for an entered address → no page. Else "Select your device": `choice` | `pair` |
| Store | | `add_or_update`, setup complete |

When adding in a reconfiguration, candidates whose id is configured are left out; if that
leaves none and something was found, the error is already configured.

The flow has no text in its code. Its texts are the keys below `setup.devices` of the
catalog of the library (`crates/ucr-integration/locales/`), in every language the catalog
has; `DeviceSetupFlow::with_texts` lays a catalog of the driver over it to change single
texts. A driver that needs other pages writes its own flow; the store works without the
scaffold.

### Abort

`SetupContext::aborted()` resolves when the setup was aborted (the token the engine cancels
already). The scaffold races `discover`, `pair` and `reconfigure` against it, so they are
dropped at once, and it checks it again before it changes the store.

## Failure-Mode Analysis

| Failure | Behaviour |
|---|---|
| The file cannot be written | The store returns the error and keeps its list; the setup fails with a message, the error is logged. |
| The file has content that is not a list of devices | `DeviceStore::open` fails; the driver decides (the Python drivers start empty). |
| The user aborts during `discover` or `pair` | The call is dropped, nothing is stored. |
| `pair` returns a device with the id of another configured device | It replaces that device (`add_or_update`), and the driver is told of a change. |
| The chosen device was removed by a second setup meanwhile | Only one setup runs at a time; a `choice` that is not in the list fails as invalid input. |
| The driver reads the changes slowly or late | It gets the differences to the current list. |
| The driver drops its `DeviceChanges` | Nothing is kept for it. |

## Risks / Trade-offs

- [A first setup empties the list, as the existing flows do] → A Remote starts a first setup
  only for a driver it has not set up.
- [Fixed pages] → The texts can be changed by key; for other pages the parts are public
  (`DeviceStore`, `SetupContext`), so another flow is little code.
- [Associated constants instead of methods for the two switches] → They are facts of the
  driver, known at compile time.

## Migration Plan

Additive. Verified with unit tests of the store and end-to-end tests of the flow with the
simulated Remote.

## Open Questions

- Three of the compared flows wait a second before their first page "for the web
  configurator". The library sends pages at once (also noted in issue #22). To be checked
  against the web configurator; it does not block this change.
