# Design

## Context

Current State Analysis at commit `3adc87b` (`main`), paths relative to `crates/ucr-integration/`:

- `src/integration.rs:561-566`: a driver with a setup flow and without `setup_data_schema` gets
  the intro page of the library (`metadata.rs:291-304`, `with_default_setup_form`), with the
  fields of `SetupFlow::first_page_fields` (`setup/mod.rs:111`).
- `src/setup/devices/mod.rs:435`: `restore_field`, the `setup_mode` dropdown that
  `first_page_fields` of `DeviceSetupFlow` returns.
- `src/setup/devices/runner.rs`:
  - `:132-138`: `setup_mode` = `restore` starts a first setup at the backup page;
  - `:226-313`: the menu, with `backup_restore` and the `expert` checkbox;
  - `:405-430`: the search page, with the address, the driver's `search_field`s and, in a first
    setup, the `expert` checkbox;
  - `:434-483`: discovery; nothing found shows the search page again, all found devices
    configured ends the setup;
  - `:667-706`: one backup page for backup and restore.
- `src/setup/devices/frame.rs`: the route as a `rust-fsm` machine; `docs/book/setup/` describes it
  in prose and tables, without a picture.
- `template/package.sh` reads `driver.json` for the id and the version; the Remote shows the
  version of the `driver.json` in the archive.
- The Remote reads the intro page (`setup_data_schema`) from `driver.json` when it installs a
  driver archive or registers an external driver. Later it fetches it with `get_driver_metadata`
  only when the driver version changed (maintainer). A page given only in code
  (`DriverMetadata::with_setup_form`) therefore never reaches the first setup.

## Goals / Non-Goals

**Goals:**

- A user who knows nothing of IP addresses sets a device up without seeing an address field.
- The intro page only informs, except for one optional checkbox.
- Every page has one clear owner, and the guide shows them.
- The Integration API's rule "no `setup_data_schema`, no setup" holds.

**Non-Goals:**

- Fields that depend on other fields (the Integration API can't show them).
- Changes to the conversation API (`SetupUi`) or to `SetupFlow` for drivers with a flow of their
  own, other than removing `first_page_fields`.
- The device page of a removal (#148, `confirm-device-removal`).

## Names

- **Intro page:** the page of `setup_data_schema` in the driver metadata. The Remote shows it at
  every setup before the driver is involved, and caches it until the driver version changes.
- **Pages of the flow:** everything after it, sent by the driver at runtime: library pages
  **[L]**, built by the standard flow, and driver pages **[D]**, built by the driver's
  `DeviceSetup` (pre-search page, pairing, settings pages, own actions).
- **Advanced setup:** the session in which the user ticked `uc.expert` on the intro page.

## The pages

Legend: **[R]** the Remote, from `setup_data_schema` · **[L]** library page · **[D]** driver page

### A first setup

```
[R] Intro                     [D] Pre-search page          (no page)          [L] Choose the device
┌────────────────────────┐    ┌────────────────────────┐                      ┌────────────────────────┐
│ Acme TV                │    │ Acme account           │                      │ Device                 │
│ Turn the TV on. It     │ ─► │ E-mail   [           ] │ ─► discovery,     ─► │ [Living room      ▾]  │
│ must be in the same    │    │ Password [           ] │    progress screen   └────────────────────────┘
│ network as the Remote. │    └────────────────────────┘          │                       │
│ ☐ Advanced setup       │     only if the driver               │ nothing found         ▼
└────────────────────────┘     returns a form                    ▼                [D] Pairing ─► [D] Settings ─► Done
                                                          [L] No device found
                                                          ┌────────────────────────┐
                                                          │ Turn the TV on and     │
                                                          │ check that it is in    │
                                                          │ the same network.      │
                                                          │ Next searches again.   │
                                                          └────────────────────────┘
```

- With a pre-search page, "nothing found" shows the pre-search page again with the message
  instead of the help page, so the user can correct what the search needs.
- When the user adds a device and all found devices are configured already, the same page shows,
  with a message that names the configured device if there is one.
- With `select_many`, the choice has a checkbox per device; pairing and settings run per device.

### A first setup with "Advanced setup" ticked

```
[R] Intro ☑ ─► [L] Advanced setup
               ┌──────────────────────────────┐
               │ Setup                        │
               │ [Search the network      ▾] │ ─► the normal path, with the enhanced settings pages
               │   Enter the address          │ ─► [L] Address ─► (driver looks there) ─► [D] Pairing ─► ...
               │   Restore a backup           │ ─► [L] Restore ─► Done
               └──────────────────────────────┘

[L] Address                          [L] Restore
┌──────────────────────────────┐     ┌──────────────────────────────┐
│ Address [ 192.168.1.20     ] │     │ Paste a backup of the        │
│ + the pre-search fields      │     │ devices of this driver.      │
│   of the driver, if any      │     │ [                          ] │
└──────────────────────────────┘     └──────────────────────────────┘
```

`Enter the address` is offered unless the driver can't look a device up by address
(`without_address_entry`).

### A later setup

```
[R] Intro ─► [L] Menu                                      ─► the chosen action
             ┌──────────────────────────────────────────┐
             │ [Configure a device                  ▾] │   normal:   Configure, Add, Remove, Reset,
             └──────────────────────────────────────────┘             the driver's actions
                                                            advanced: + Back up, Restore, Log level

 Configure ─► [L] Device ─► [D] Settings ─► Done          (no device page with one device)
 Add       ─► the paths of a first setup; the new device is added
 Remove    ─► [L] Device ─► Done                           (the device page also with one device)
 Reset     ─► the paths of a first setup; the new device replaces all
 Back up   ─► [L] Backup (the text to copy) ─► Done        (changes nothing)
 Restore   ─► [L] Restore ─► Done
```

### A driver without setup

No `setup_data_schema`: the Remote installs the driver without a setup, as the Integration API
defines. A setup flow registered without `setup_data_schema` is not used, and `bind` logs a
warning.

## Decisions

- **Discovery is the normal path.** The search page with its address field leaves the normal
  path; the address is an advanced choice. Alternative: keep the address field with a better
  note; rejected, users don't read the note.
- **The advanced setup is chosen on the intro page.** One checkbox, unticked, is the only way to
  choose it without an extra page for every user. The Remote sends the intro page's values with
  every setup, so the choice also applies to the menu of a later setup. Alternatives: a page of
  its own (rejected, every user clicks through it for an edge case); a dropdown on the search page
  (rejected, the search page leaves the normal path).
- **One switch for everything advanced:** the address, restore, backup, the log level and the
  driver's enhanced settings pages (`SettingsContext::expert`, `SetupUi::expert`,
  `Search::expert`). `with_expert_options` goes; the switch is there when the intro page has the
  checkbox.
- **`DeviceSetup::search_form(&self, ctx: &SearchContext) -> Option<Form>`** gives the
  pre-search page; its values reach `discover` in `Search::values`. `discover` rejecting them
  with `InvalidInput` shows the page again with the message. On the address path its fields
  follow the address on one page. In tests, `SetupScript::search` gives the search of the
  normal path, without an address, and `SetupScript::address_search` the one of the address
  page.
- **Help page instead of an address form** when nothing is found and there is no pre-search page:
  a confirmation whose Next searches again; the driver words it with `with_texts`
  (`setup.devices.not_found.note`).
- **The choice page also for one found device** on the search path: the user sees which device
  is set up. At an entered address, one device is paired without a choice, as today.
- **No intro page of the library.** `bind` checks the metadata: a setup flow without
  `setup_data_schema` is not used, with a warning; a `DeviceSetupFlow` whose intro page has no
  field `uc.expert` logs a warning that names the field. `SetupFlow::intro_fields` returns a
  `Vec<String>`, so a flow that wraps another can add its own ids to the inner flow's.
- **The intro page belongs in `driver.json`.** The Remote reads it from there at installation
  and registration, so a page in code alone is missing at the first setup and two copies can
  differ. A driver reads its metadata with `from_json(include_str!("../driver.json"))`, as the
  template does. `DriverMetadata::with_setup_form` stays, with docs that say so: the examples and
  the tests run without a `driver.json`, and `DeviceSetupFlow::advanced_field` gives them the
  checkbox with its label in every language of the library. The guide shows the
  JSON of the intro page with the checkbox `uc.expert`. `package.sh` warns, and does not fail,
  without `setup_data_schema`: a driver without setup is valid.
- **Own menu actions are normal or advanced.** `MenuAction::advanced()` shows an action only in
  the menu of the advanced setup; by default it is in both.
- **Field and step ids:** the fields of the library have ids with the prefix `uc.`, public in
  `field_ids`: `uc.expert` on the intro page; `uc.mode` on the advanced page with `search`,
  `address`, `restore`; `uc.address`, `uc.choice`, `uc.device`, `uc.action`, `uc.config`,
  `uc.log_level`. Unprefixed, a driver's pre-search field such as the note `info` had the id of a
  library field and was left out of the address page without a warning (second review of
  #150). With the prefix, the driver's fields are its own; one whose id starts with `uc.` is left
  out of the pre-search and the choice page, with an error in the log, as an own menu action
  with the id of a library action is. `SearchContext::address_page` tells the driver which page
  its fields are for, so it can leave out a field that duplicates the address. The log names
  the steps `menu`, `device`, `advanced`, `search`, `address`, `discover`, `not_found`, `choice`,
  `pair`, `settings.<page>`, `action`, `backup`, `restore`, `log_level`, `store`.

## API sketch

```rust
impl DeviceSetup for AcmeSetup {
    // New, optional: the page before discovery.
    fn search_form(&self, ctx: &SearchContext) -> Option<Form> {
        Some(Form::new("Acme account").field(Field::text("email", "E-mail")))
    }
    async fn discover(&self, search: &Search) -> Result<Vec<Candidate<Found>>, SetupError> {
        let email = search.values().text("email")?; // also with `search.address()` when entered
        ...
    }
}

// A driver action for experts only.
let resync = MenuAction::for_device("resync", "Read the inputs again").advanced();
```

The intro page in `driver.json`:

```json
"setup_data_schema": {
  "title": { "en": "Acme TV" },
  "settings": [
    { "id": "info", "label": { "en": "Acme TV" },
      "field": { "label": { "value": { "en": "Turn the TV on. It must be in the same network as the Remote." } } } },
    { "id": "uc.expert", "label": { "en": "Advanced setup" },
      "field": { "checkbox": { "value": false } } }
  ]
}
```

Removed: `with_expert_options`, `without_search_page` (replaced by `without_address_entry`),
`search_field` (replaced by `search_form`), `restore_field`, `SetupFlow::first_page_fields`.
New: `DeviceSetup::search_form`, `SearchContext` (with `address_page`), `without_address_entry`,
`MenuAction::advanced`, `DeviceSetupFlow::advanced_field`, `SetupFlow::intro_fields` (the fields
of the intro page a flow reads, which `bind` checks), the module `field_ids`,
`SetupScript::address_search`. `SetupScript::first_page` is renamed `intro`.
`choice_field`, `select_many`, `single_device`, `with_log_level` and `with_texts` stay.

## Risks / Trade-offs

- [A driver forgets the checkbox on its intro page] → no restore and no address entry; `bind`
  warns, the template's `driver.json` has it.
- [A driver that builds its intro page in code only] → the Remote misses it at the first
  setup; the guide and the docs of `with_setup_form` say to give it in `driver.json`.
- [The intro page is cached until the version changes] → the checkbox's label is the driver's
  text in `driver.json`; it does not depend on the SDK version.
- [Breaking for drivers on `main`] → no release yet; the guide's porting notes list the
  replacements.
- [A device that discovery can't find] → the advanced setup's address entry, which support can
  point to.

## Resolved Questions

1. **Where the Remote takes the intro page from:** from `driver.json` at installation and
   registration, later from `get_driver_metadata` when the version changed. Hence
   `driver.json` as the one source, see Decisions.
2. **Own menu actions:** they show in the normal menu by default; the driver marks an action
   advanced-only with `MenuAction::advanced()`.
