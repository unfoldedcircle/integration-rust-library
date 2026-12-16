# The pages of a setup

This chapter shows which pages a user sees in a setup with the standard flow, who makes each page, and when it shows.
The examples set up an imaginary Acme TV.

## Names

- **Intro page:** the page of `setup_data_schema` in the driver metadata. The Remote shows it at every setup, before the
  driver is involved, and keeps it until the driver version changes.
- **Pages of the flow:** every page after it, which the driver sends while the setup runs. A **library page [L]** is
  built by the standard flow: the menu, the choice, the advanced page and so on. A **driver page [D]** is built by the
  driver's `DeviceSetup`: the pre-search page, the pairing, the settings pages and its own actions.
- **Advanced setup:** a setup in which the user ticked the checkbox `uc.expert` ("Advanced setup") on the intro page.

Legend of the pictures: **[R]** the Remote, from `setup_data_schema` · **[L]** library page · **[D]** driver page

## The intro page

The Remote reads the intro page from `driver.json` when it installs the driver archive or registers an external driver.
Later it asks the driver for its metadata only when the driver version changed. So:

- The intro page belongs in `driver.json`. A page that only the code sets, with `DriverMetadata::with_setup_form`, is
  missing at the first setup. Read the metadata from `driver.json` with `DriverMetadata::from_json`, as the template
  does.
- Keep it to information: what the driver does, and what the user needs for the setup. The Remote shows the same page
  at every setup, also long after the driver changed.
- For the standard flow, add the checkbox `uc.expert`. Without it there is no advanced setup: no address, no backup,
  no restore. Binding logs a warning that names the missing field.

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

**A driver without setup** has no `setup_data_schema`: the Remote installs it without a setup, as the Integration API
defines. A setup flow registered without the intro page is not used, and the driver logs a warning when it binds. The
template's `package.sh` warns about a `driver.json` without it.

## A first setup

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

- No address field: the driver searches the network. A user who knows nothing of IP addresses sets the TV up.
- The pre-search page shows only when the driver's `search_form` returns a form.
- With a pre-search page, "nothing found" shows the pre-search page again with the message instead of the help page,
  so the user can correct what the search needs.
- When the user adds a device and all found devices are configured already, a page like it, "No new device found",
  says so and names the configured device if there is one. Its Next searches again too.
- With `select_many`, the choice has a checkbox per device; pairing and settings run per device.

## A first setup with "Advanced setup" ticked

```
[R] Intro ☑ ─► [L] Advanced setup
               ┌──────────────────────────────┐
               │ Setup                        │
               │ [Search the network      ▾] │ ─► the normal path, with the advanced settings pages
               │   Enter the address          │ ─► [L] Address ─► (driver looks there) ─► [D] Pairing ─► ...
               │   Restore a backup           │ ─► [L] Restore ─► Done
               └──────────────────────────────┘

[L] Address                          [L] Restore
┌──────────────────────────────┐     ┌──────────────────────────────┐
│ Address [ 192.0.2.20       ] │     │ Paste a backup of the        │
│ + the pre-search fields      │     │ devices of this driver.      │
│   of the driver, if any      │     │ [                          ] │
└──────────────────────────────┘     └──────────────────────────────┘
```

`Enter the address` is offered unless the driver can't look a device up by its address (`without_address_entry`).
Adding a device offers no restore. With only one mode left, the advanced page is skipped. The device at an entered
address is paired without a choice; nothing found there shows the address page again with the message.

## A later setup

```
[R] Intro ─► [L] Menu                                      ─► the chosen action
             ┌──────────────────────────────────────────┐
             │ [Configure a device                  ▾] │   normal:   Configure, Add, Remove, Reset,
             └──────────────────────────────────────────┘             the driver's actions
                                                            advanced: + Back up, Restore, Log level,
                                                                        the driver's advanced actions
 Configure ─► [L] Device ─► [D] Settings ─► Done          (no device page with one device)
 Add       ─► the paths of a first setup; the new device is added
 Remove    ─► [L] Device ─► Done                           (the device page also with one device)
 Reset     ─► the paths of a first setup; the new device replaces all
 Back up   ─► [L] Backup (the text to copy) ─► Done        (changes nothing)
 Restore   ─► [L] Restore ─► Done
```

The Remote sends the values of the intro page with every setup, so the checkbox also decides the menu of a later
setup. [The standard flow](standard-flow.md) has the details of each step.
