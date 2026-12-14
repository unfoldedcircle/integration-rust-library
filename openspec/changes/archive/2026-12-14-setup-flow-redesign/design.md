# Design

## Context

See proposal.md (Why). Current State Analysis at commit `05e8451` (`main`), paths relative to
`crates/ucr-integration/`:

- `src/setup/devices.rs` (522 lines) holds the standard flow.
  - The `DeviceSetup` trait (`:94-155`) has `discover(&SetupContext, Option<&str>)`, `pair` and
    `reconfigure`, each with the whole `SetupContext`, so each can show any page. Two constants
    switch steps: `ASKS_ADDRESS` (`:103`) and `RECONFIGURES` (`:107`).
  - The flow is one `async fn run` (`:496-504`) with the helpers `menu` (`:272-347`),
    `backup_restore` (`:351-385`), `expert` (`:390-414`), `add` (`:418-478`) and `store`
    (`:481-493`).
  - Nothing found ends the setup as not found (`:437-439`).
  - `discover` and `pair` run under `unless_aborted` (`:513-522`).
- `src/setup/mod.rs`: `SetupContext::ask_again(form, message)` (`:275-281`) and `confirm`
  (`:291-296`). There is no way to show a confirmation with an error.
- `src/engine/core.rs:948-950` drops the error message of a confirmation page. A form error is
  sent as `INVALID_INPUT`, or for an API below 0.19 as a text at the top of the form (`:940-943`).
- Users of the trait:
  - the example `examples/devices.rs` (205 lines);
  - `tests/device_setup.rs` (703 lines, 10 tests);
  - `docs/porting.md:105-107`.
- Live tests on a Remote with its web configurator (the local example `setup_wait`):
  - a page or the result that the driver sends while a confirmation waits replaces it;
  - a confirmation sent again with `INVALID_INPUT` shows the error;
  - the next page shows no error.

  The core, the web configurator and the Remote UI behave so by their sources too:
  - a new page replaces the one that waits;
  - a repeated form with `INVALID_INPUT` keeps the values the user entered.

## Goals / Non-Goals

**Goals:**
- The standard flow covers the setups of the existing drivers.
- Pages can be added to it without writing the flow again.
- The trait shows which page belongs to whom, and a driver cannot store, skip steps or show
  pages outside pairing and its own actions.

**Non-Goals:**
- Back navigation (the frame is prepared for it).
- Declared pages for own actions.
- Reauthentication.
- Changes of the Integration API: E1 and E2 are proposed for the spec text separately; E3 to E13
  are later.

## Decisions

### D1. Three kinds of page

| Kind | Pages | Built by | Shown, shown again, aborted by |
|---|---|---|---|
| Library page | menu, device, search, choice, backup, log level | library; driver adds fields | library |
| Declared page | the driver's settings pages | driver: `settings_form` | library |
| Conversation | pages in `pair`, `action` | driver, through `SetupUi` | driver, through `SetupUi` |

A page that is "form in, values out" is a declaration: the library shows it, shows it again on
invalid input and tests it as a plain function. Pairing is a conversation, because a session
with the device spans its pages; as declared steps it would have to be moved through state by
hand. Alternatives:
- everything a conversation: today's API, rejected in the proposal;
- everything declared: pairing state by hand.

### D2. The frame: a state machine on `rust-fsm`

The route is a `StateMachineImpl` (rust-fsm 0.8, `default-features = false, features =
["std"]`), internal to the library:

- States: `Step { Start, Menu, Device, Search, Discover, Choice, Pair, Settings(usize), Action,
  Backup, LogLevel, Store, Done }`.
- Events: `Event { Begin { configured }, Chose(MenuChoice), Searched, Found, SearchAgain, Chosen,
  Next(Option<usize>), NextDevice, Rejected, Finished { changed }, Stored }`.
- Outputs: `Enter(step)`, or `Reshow` for `Rejected`.

A runner does the work of a step, turns its result into an event and feeds it to the machine.
- **Steps a setup does not need** are passed at once with their event, so the log shows every
  step: the choice for one device at an entered address, the device page with one device to
  choose from, and a settings page without a form.
  The choice at an address is shown all the same when the driver added a field to it
  (`choice_field`): the user has to answer that field.
- **An event the machine refuses** is a bug of the library: logged as an error, and the setup
  ends with `OTHER`.
- **Errors are not events.** An abort, a failed pairing, a store that cannot be written, nothing
  found without a search page, or all found devices configured already end the setup in any
  step, outside the machine. With `select_many`, one failure ends it before anything is stored.
- **Page names:** the machine knows a settings page by its index; the runner maps it to the
  name in `SETTINGS_PAGES` for the page id `settings.<page>`.

The rules of the route:
- settings pages only go forward;
- `Rejected` keeps the step;
- `NextDevice` pairs the next chosen device (`select_many`).

Alternatives:
- the flow as one `async fn`, as today: the route is spread over helpers and cannot be tested
  without a socket;
- the `state_machine!` macro: guards such as "only forward" need a `match` anyway;
- a hand-written enum without the crate: the maintainer asked for `rust-fsm`, as in the other
  projects, and it fits.

A scratch crate checked the transition function against four tests (first setup with two
settings pages and a rejected page, configure from the menu, nothing found, refused events).

### D3. The driver API

```rust
pub trait DeviceSetup: Send + Sync + 'static {
    type Device: DeviceConfig;
    type Found: Send + 'static;
    const SETTINGS_PAGES: &'static [&'static str] = &["settings"];

    fn discover(&self, search: &Search)
        -> impl Future<Output = Result<Vec<Candidate<Self::Found>>, SetupError>> + Send;
    fn pair(&self, ui: &mut SetupUi, found: Self::Found)
        -> impl Future<Output = Result<Self::Device, SetupError>> + Send;
    fn settings_form(&self, page: &str, device: &Self::Device, ctx: &SettingsContext) -> Option<Form> { None }
    fn apply_settings(&self, page: &str, device: Self::Device, input: &InputValues)
        -> impl Future<Output = Result<Self::Device, SetupError>> + Send { async { Ok(device) } }
    fn menu_actions(&self) -> Vec<MenuAction> { Vec::new() }
    fn action(&self, ui: &mut SetupUi, action: &str, device: Option<Self::Device>)
        -> impl Future<Output = Result<Option<Self::Device>, SetupError>> + Send;   // default: not supported
}

impl<S: DeviceSetup> DeviceSetupFlow<S> {
    pub fn new(setup: S, devices: DeviceStore<S::Device>) -> Self;
    pub fn search_field(self, field: impl Into<Field>) -> Self;
    pub fn without_search_page(self) -> Self;
    pub fn choice_field(self, field: impl Into<Field>) -> Self;
    pub fn select_many(self) -> Self;
    pub fn single_device(self) -> Self;
    pub fn with_texts(self, texts: &Catalog) -> Self;
    pub fn with_expert_options(self) -> Self;
    pub fn with_log_level(self, log: LogHandle) -> Self;          // feature `logging`
}

impl SettingsContext {  // what a settings page is built for
    pub fn new(is_new: bool, expert: bool) -> Self;
    pub fn is_new(&self) -> bool;
    pub fn expert(&self) -> bool;
}

impl Search {   // what the user entered on the search page
    pub fn address(&self) -> Option<&str>;
    pub fn values(&self) -> &InputValues;
    pub fn discovery(&self) -> Discovery;
    pub fn language(&self) -> Option<&str>;
    pub fn expert(&self) -> bool;
}

impl SetupUi {  // a conversation: pages, nothing else
    pub async fn ask(&mut self, form: Form) -> Result<InputValues, SetupError>;
    pub async fn ask_again(&mut self, message: impl Into<Text>) -> Result<InputValues, SetupError>;
    pub async fn confirm(&mut self, page: Confirmation) -> Result<(), SetupError>;
    pub async fn wait_for<T>(&mut self, page: Confirmation, work: impl Future<Output = T> + Send)
        -> Result<T, SetupError>;
    pub fn answers(&self) -> &InputValues;
    pub fn expert(&self) -> bool;
    pub fn discovery(&self) -> Discovery;
    pub fn language(&self) -> Option<&str>;
    pub fn text(&self, key: &str) -> Text;
    pub fn format(&self, key: &str, args: &Args) -> Text;
}

impl MenuAction {
    pub fn new(id: impl Into<String>, label: impl Into<Text>) -> Self;          // no device
    pub fn for_device(id: impl Into<String>, label: impl Into<Text>) -> Self;   // the chosen device
}
```

Usage, a receiver with two settings pages (the full examples are in the scratch crate of the
review, to become `examples/devices.rs` and the rustdoc):

```rust
impl DeviceSetup for ReceiverSetup {
    type Device = Receiver;
    type Found = avr::Info;
    const SETTINGS_PAGES: &'static [&'static str] = &["connection", "zones"];

    async fn discover(&self, search: &Search) -> Result<Vec<Candidate<avr::Info>>, SetupError> {
        let found = match search.address() {
            Some(address) => vec![avr::probe(address).await
                .map_err(|_| SetupError::invalid_input("No receiver at this address."))?],
            None => avr::search(search.discovery()).await,
        };
        Ok(found.into_iter().map(|r| Candidate::new(r.serial.clone(), r.model.clone(), r)).collect())
    }

    async fn pair(&self, _ui: &mut SetupUi, r: avr::Info) -> Result<Receiver, SetupError> {
        Ok(Receiver::new(r))   // no pairing: the device is set up at once
    }

    fn settings_form(&self, page: &str, receiver: &Receiver, _is_new: bool) -> Option<Form> {
        match page {
            "connection" => Some(Form::new("Connection").field(/* … */)),
            "zones" if receiver.zones > 1 => Some(Form::new("Zones").field(/* … */)),
            _ => None,
        }
    }

    async fn apply_settings(&self, page: &str, mut receiver: Receiver, input: &InputValues)
        -> Result<Receiver, SetupError> {
        match page {
            "connection" => receiver.volume_step = input.parse("volume_step")?,
            _ => receiver.zone_names = input.text("zones")?.to_owned(),
        }
        Ok(receiver)
    }
}
```

`Search` and `SetupUi` wrap the `SetupContext` of the setup; `SetupUi` lends it for the
conversation and gives no access to the store, the integration handle or the steps.

The values of the first page of the driver metadata (`SetupContext::values`) are not lost:
`Search::values` has them before those of the search page, and `SetupUi::answers` has the first
page, then the search page, then the choice page; a later page wins for the same id. In an
action, `answers` has the values of the first page. `Search::address` is the address of the
search page only.

**Breaking:** `DeviceSetup` and `DeviceSetupFlow` change, as listed in the proposal.
`SetupFlow`, `SetupContext`, `Form`, `Confirmation` and `Candidate` stay; their additions are
not breaking.

### D4. Showing a page again sends the identical page

`ask_again(message)` and a rejected declared page send the last page unchanged with
`INVALID_INPUT`:
- both UIs keep the values the user entered on an identical page, so the library sends no
  values back, and never a password;
- for an API below 0.19 the message goes at the top of the page, as today.

`SetupContext::ask_again(form, message)` keeps its signature. `SetupUi::ask_again` without an
`ask` before it in the same conversation is a bug of the driver: logged as an error, and the setup
ends with `OTHER`.

### D5. `wait_for`

`wait_for(page, work)` shows a confirmation page and races the work against the answer and the
abort:
- **The work is done first:** it returns the value; the next page or the result replaces the
  page (live test E1).
- **A confirmation comes first:** it was answered with 200 by the engine as today; `wait_for`
  keeps waiting for the work.
- **The page is declined, or the setup aborted:** the work is dropped and it fails as aborted.

The page is not cancelled on the Remote: the next page replaces it. `wait_for` sets no time
limit of its own; the setup timeout applies.

`SetupContext::wait_for` has the same signature, for own flows.

### D6. An error on a confirmation

`Confirmation::error(message)` gives a confirmation page an error. It works with `confirm` and
`wait_for`, in `SetupContext` and `SetupUi`; a page shown again is the same page with
`.error(…)`. A second method such as `confirm_again` would do the same.

`src/engine/core.rs` sends the error of a confirmation as it does for a form (live test E2):
`INVALID_INPUT` for an API of 0.19 or newer, and the message at the top of the page text below
that.

### D7. Page ids and log

`Form::id(id)` and `Confirmation::id(id)` name a page. They are not sent today; with E4 they
would be. Library pages get their step name as id: `search`, `choice`, `menu`, `device`,
`backup`, `log_level`, and `settings.<page>` for a settings page. Entering a step is logged at debug with
the step, the page id and the setup.

### D8. Nothing found shows the search page again

`discover` returning nothing, or `invalid_input`, raises `SearchAgain`: the search page is shown
again with the message. This is a dead end today: the user has to start the setup again to
correct an address. Without a search page there is nothing to correct, so the setup fails as
not found, as today. If all found devices are configured already, adding fails as already
configured, as today. A device found a second time, by its id, is left out with a warning, so
the choice and the checkboxes of `select_many` name each device once.

### D9. Settings pages

- **The pages** come from `SETTINGS_PAGES`, in that order. Each page is built from the device as
  the earlier pages left it, and `None` skips it.
- **Configure:** the menu offers `configure` if, for any configured device, at least one page
  has a form (`settings_form` without I/O makes this cheap). The device page offers only the
  devices with a form.
- **Ids:** a device returned with the id of another configured device fails as already
  configured, as today. The id is checked after pairing and again after the last settings page,
  before the device is kept for the store: against the devices of the same setup
  (`select_many`), and when adding or configuring against the configured devices.
- **Storing:** values are kept in memory between pages; the device is stored after the last
  page.

### D10. The menu

- **The menu has the actions only**, in the field `action`. `configure` is selected when
  offered, else `add`, else (`single_device`) `reset`: most existing integrations open on
  *Configure*.
- **An action for a device** (`configure`, `remove`, an own action made with `for_device`)
  enters `Step::Device`: a page `device` with the dropdown `device` of the configured devices,
  titled with the label of the action. With one device to choose from, the step is passed with
  that device. The Integration API cannot show a field depending on another one, so one page
  with a device dropdown for every action would ask for a device that `add`, `reset` and
  `backup_restore` do not use.
- **Enhanced options** (`with_expert_options`), as existing drivers have them ("Configure
  enhanced options"): a checkbox `expert` on the first page of a first setup (search page, or
  choice page without one) and in the menu. The chosen action runs as without it; the driver
  sees the choice in `SettingsContext::expert` (`settings_form`, which takes a
  `SettingsContext` with `is_new` instead of a `bool`), `SetupUi::expert` (`pair`, `action`)
  and `Search::expert` (`discover`). `configure` is offered if a device has a form with or
  without them; chosen without them when only they give a form, the menu is shown again with
  `error.only_enhanced`. Before, the checkbox replaced the chosen action with the log level
  page.
- **The log level** (`with_log_level`) is the last action of the menu, `log_level`, an id the
  library reserves. Its page (`Step::LogLevel`) needs no device and changes no device.
- **A dropdown is sent with an item selected**: the one set with `DropdownField::selected`, or
  the first. A UI is not expected to select the first item of a dropdown without a value.
- **Own actions:**
  - they come after the library's actions;
  - an id that is one of the library's (`add`, `configure`, `remove`, `reset`,
    `backup_restore`) is left out, with an error in the log;
  - an action made with `for_device` is offered only with configured devices, and gets the
    chosen device;
  - a device the action returns takes the place of the chosen device; an action without a device
    adds it, or replaces the device with its id.
- **`single_device`:**
  - the menu has no `add`/`remove`, and there is no device page;
  - `configure` and the device actions get the one stored device;
  - `reset` is offered also when no device is stored: it is the way to set one up;
  - a first setup replaces it, as today;
  - `select_many` has no effect;
  - the store keeps one device: a device that an action without a device returns replaces it, and
    a backup with more than one device is refused on the backup page with a message.
- **`select_many`:**
  - the choice page has a checkbox per found device, with the id `choice.<device id>`; none
    ticked shows the page again with a message;
  - the devices are paired and configured one after the other (`NextDevice`) and stored in one
    write; if one fails, none are stored.
- **New texts** of the catalog under `setup.devices.error`: `one_device` (a backup with more than one device for
  `single_device`), `none_chosen` (`select_many` without a tick) and `not_valid` (an
  invalid-input error of `apply_settings` without a message).

### D11. Storing and abort

As today: the store is written in `Step::Store` only, and only if the setup was not aborted.
`discover`, `pair`, `action` and `apply_settings` run under the abort signal, so an abort drops
them.

## Risks / Trade-offs

Failure Mode Analysis (setup dispatch, engine pages, files in the config directory):

- [A driver's conversation runs on after an abort] → it is dropped by the abort signal, as
  `pair` is today; the store is not written after an abort.
- [The frame refuses an event: a bug] → logged as an error; the setup ends with `OTHER`; no
  panic.
- [A late answer to a page that `wait_for` replaced] → the existing rule for a question that
  was given up applies: dropped, or refused if it is of the other kind of page.
- [`wait_for` work that never ends] → the setup timeout ends the setup and drops the work.
- [A Remote below API 0.19 with a confirmation error] → the message is sent as text at the top
  of the page, as for forms.
- [An older Remote that needs a pause between pages] → a page, also one that `wait_for` or the
  frame sends, and the result go out no sooner than 100 ms after the user's last answer or the
  start of the setup (`Pace`). A page that follows a page the user did not answer, such as the
  next page after `wait_for`, waits only for what is left of those 100 ms.
- [`select_many` with many devices] → a store write per setup, not per device; the store's own
  limits apply.

Trade-offs:
- [Two models, declared and conversation] → the rustdoc of the trait lists which method is
  which; revisit after three ported drivers.
- [A new dependency] → `rust-fsm` 0.8, MIT, small, without default features.

## Migration Plan

- No released driver uses `DeviceSetup`; the example, the tests and `docs/porting.md` are
  ported in this change.
- **Verification:**
  - unit tests of the frame (`--all-features` and `--no-default-features`);
  - end-to-end tests with the Remote simulator for every requirement of the delta, built with
    all features and with no default features;
  - a manual run of `examples/devices.rs` against a Remote with its web configurator: a page
    moving on by itself, a confirmation error, a rejected settings page.

## Open Questions

- Back navigation (E12) needs an Integration API change first; the frame takes one more event
  then.
- Whether the two models (D1) hold up: to review after three drivers are ported.
- Testing a driver: `InputValues` implements `FromIterator<(K, V)>`, so `settings_form` and
  `apply_settings` are tested as plain functions. A follow-up adds test helpers for `Search`
  and a scripted `SetupUi` to `ucr-integration-testing`, so `discover` and conversations can
  be tested without the Remote simulator.
