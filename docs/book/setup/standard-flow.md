# The standard flow

## What the user sees

**A first setup**, after the first page. The first page of the library has the choice `setup_mode` between setting up a
new device (`new`, selected) and restoring a backup (`restore`). A restore shows the backup page empty; the pasted list
becomes the devices, without the steps below. A driver with a first page of its own adds `DeviceSetupFlow::restore_field`
to it to offer the restore (`with_setup_form`). A first page in `setup_data_schema` of `driver.json` needs the same
dropdown, written out; without it, a first setup never restores:

```json
{
  "id": "setup_mode",
  "label": { "en": "Setup" },
  "field": {
    "dropdown": {
      "value": "new",
      "items": [
        { "id": "new", "label": { "en": "Set up a new device" } },
        { "id": "restore", "label": { "en": "Restore a backup" } }
      ]
    }
  }
}
```

1. **Search** (`search`): an address that may stay empty, and the fields the driver adds with `search_field`. Without
   a search page (`without_search_page`), the setup starts at the next step.
2. **Discover** (`discover`, no page): the driver finds the devices for the search. Nothing found, or an address the
   driver rejects, shows the search page again with the message.
3. **Choice** (`choice`): a dropdown of the found devices, or a checkbox per device with `select_many`, and the fields
   the driver adds with `choice_field`. Not shown for the one device at an entered address, unless the driver added a
   field to it.
4. **Pair** (`pair`): the driver sets the chosen device up, with the pages it needs.
5. **Settings** (`settings.<page>`): the driver's settings pages, in the order of `SETTINGS_PAGES`. A page without a
   form is skipped.
6. **Store** (`store`, no page): the library stores the device in place of all devices stored before.

With `select_many`, steps 4 and 5 run for each chosen device, and all are stored together.

**A later setup** starts with the **menu** (`menu`): a dropdown of the actions (`action`). `configure` is selected
when it is offered, `add` otherwise, and `reset` for `single_device` without settings:

| Action | Offered when | What it does |
|---|---|---|
| `configure` | a configured device has a settings form | asks for the device, then its settings pages, then store |
| `add` | not `single_device` | the steps of a first setup; the device is added to the others |
| `remove` | a device is configured, not `single_device` | asks for the device, then removes it |
| `reset` | a device is configured, or `single_device` | the steps of a first setup; replaces all devices |
| `backup_restore` | always | the devices as JSON text to copy; a list pasted back replaces them |
| the driver's own actions | `menu_actions`; one made with `MenuAction::for_device` only when a device is configured | for `MenuAction::for_device`, asks for the device; then the driver's conversation `action`, then store what it returns |

An action for a device asks for the device on the **device page** (`device`): a dropdown of the configured devices
(`device`), titled with the label of the action. For `configure` it lists only the devices with a settings form. With
one device to choose from, and always with `single_device`, the page is skipped, except for `remove`: the user confirms
a removal on the page, also of the only device. The other actions need no device and
show no device page. The Integration API cannot show a field depending on another one, so the menu cannot ask for a
device only for some actions.

With `with_log_level`, the menu has the action `log_level` as its last entry. It shows a page where the user overrides
the log level of the driver or sets it back. It needs no device.

**Enhanced options.** With `with_expert_options`, a checkbox `expert` ("Configure enhanced options") is on the first
page of a first setup (the search page, or the choice page without one) and in the menu of a later setup. It doesn't
replace anything: the chosen action runs as without it, and the driver decides what more to show. The driver learns
the choice in every call where it could show more:

| Where | How |
|---|---|
| `settings_form` | `SettingsContext::expert()`: return more fields, or a page only then |
| `pair` and `action` | `SetupUi::expert()`: ask more in the conversation |
| `discover` | `Search::expert()` |

In the menu it counts for `add`, `configure`, `reset` and the own actions; `remove` and `backup_restore` ignore it.
`configure` is offered if a configured device has a settings form with or without the enhanced options. If the user
chooses it without them and only the enhanced options have a form, the menu is shown again with a message.

The steps are logged at debug level with their name and the id of their page: `menu`, `device`, `search`, `discover`,
`choice`, `pair`, `settings.<page>`, `action`, `backup`, `log_level` and `store`.

## Three kinds of page

| Kind | Pages | Built by | Shown, shown again and aborted by |
|---|---|---|---|
| Library page | menu, device, search, choice, backup, log level | the library; the driver adds fields with `search_field` and `choice_field` | the library |
| Declared page | the settings pages, named in `SETTINGS_PAGES` | the driver: `settings_form` returns the form, `apply_settings` takes the values | the library |
| Conversation | the pages of `pair` and `action` | the driver, through `SetupUi` | the driver, through `SetupUi` |

A declared page is a form in and values out: the library shows it, shows it again when the values are rejected, and
handles the abort. A pairing is a conversation, because a session with the device spans its pages: a PIN, a
confirmation on the device, a wait for the device.

## The rules

- **The library stores, the driver never stores.** The devices are stored in the step `store`, after the last page,
  and only if the setup was not aborted. The running driver learns of them from `DeviceStore::changes`, as
  [`devices.rs`](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/crates/ucr-integration/examples/devices.rs) shows.
- **The driver holds a `SetupUi` only in a conversation:** in `pair` and `action`. `discover` gets a `Search` and shows
  no page. `settings_form` is a plain function without I/O; the library also calls it to know whether the menu offers
  `configure`. `apply_settings` shows no page.
- **The library drops the call when the setup is aborted:** `discover`, `pair`, `apply_settings` and `action`. Do not
  catch the abort; end what has to end in a `Drop`.
- **Invalid input shows a page again where the library owns the page.** An error of the kind `InvalidInput` from
  `discover` shows the search page again with its message, and from `apply_settings` the same settings page. Any other
  error ends the setup. In a conversation, the driver shows its page again itself, with `SetupUi::ask_again` or
  `Confirmation::error`.
- **The id of a device is its identity.** `Candidate::new` takes the id the device will have when it is stored
  (`DeviceConfig::id`). A device found twice with the same id is left out with a warning. When the user adds a device,
  devices that are configured already are left out of the choice, and a paired device that is configured already is
  refused with an error that names it. A device with several ids, or one whose id changes with a firmware update,
  implements `DeviceConfig::matches` to know each of its ids. A device that `pair`, `apply_settings` or `action`
  returns with the id of another configured device is refused as already configured.
- **The values of earlier pages are kept.** `Search::values` has the values of the first page and of the search page;
  `SetupUi::answers` also those of the choice page. A later page wins for the same id. In an action, `answers` has the
  values of the first page.
