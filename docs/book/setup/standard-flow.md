# The standard flow

## What the user sees

[The pages of a setup](pages.md) shows the pages as pictures. This section names each step, with the id of its page
in parentheses.

**A first setup**, after the intro page:

1. **Advanced** (`advanced`): only in the advanced setup, a dropdown `uc.mode` with `search` (selected), `address`,
   unless the flow is `without_address_entry`, and `restore`. With one mode left, the page is skipped. `restore` shows
   the **restore** page (`restore`), with an empty text field; the pasted list becomes the devices, without the steps
   below. A list the driver refuses in `check_restore` shows the page again with its message.
2. **Pre-search** (`search`): the driver's page from `search_form`, if it returns one: what the search needs, such as
   an account. Not shown on the address path.
3. **Address** (`address`): only for the mode `address`, the address, followed by the fields of the pre-search page.
   An empty address is refused on the page.
4. **Discover** (`discover`, no page): the driver finds the devices: in the network, or at the entered address.
   Nothing found, or an error of the kind `InvalidInput`, shows the address or the pre-search page again with the
   message. Without either, the page **No device found** (`not_found`) says how to make the device findable; its Next
   searches again. When adding a device finds only configured ones, the same page is titled "No new device found".
5. **Choice** (`choice`): a dropdown of the found devices, or a checkbox per device with `select_many`, and the fields
   the driver adds with `choice_field`. Also shown for one device found in the network, so the user sees which device
   is set up; not shown for the one device at an entered address, unless the driver added a field to it.
6. **Pair** (`pair`): the driver sets the chosen device up, with the pages it needs.
7. **Settings** (`settings.<page>`): the driver's settings pages, in the order of `SETTINGS_PAGES`. A page without a
   form is skipped.
8. **Store** (`store`, no page): the library stores the device in place of all devices stored before.

With `select_many`, steps 6 and 7 run for each chosen device, and all are stored together.

**A later setup** starts with the **menu** (`menu`): a dropdown of the actions (`uc.action`). `configure` is selected
when it is offered, `add` otherwise, and `reset` for `single_device` without settings:

| Action | Offered when | What it does |
|---|---|---|
| `configure` | a configured device has a settings form | asks for the device, then its settings pages, then store |
| `add` | not `single_device` | the steps of a first setup, without the restore; the device is added to the others |
| `remove` | a device is configured, not `single_device` | asks for the device, then removes it |
| `reset` | a device is configured, or `single_device` | the steps of a first setup; replaces all devices |
| `backup` | advanced setup, a device is configured | the devices as JSON text to copy; changes nothing |
| `restore` | advanced setup | an empty text field; a list pasted there replaces the devices, once the library's checks and the driver's `check_restore` accept it |
| the driver's own actions | `menu_actions`; one made with `MenuAction::for_device` only when a device is configured, one made `advanced()` only in the advanced setup | for `MenuAction::for_device`, asks for the device; then the driver's conversation `action`, then store what it returns |

An action for a device asks for the device on the **device page** (`device`): a dropdown of the configured devices
(`uc.device`), titled with the label of the action. For `configure` it lists only the devices with a settings form. With
one device to choose from, and always with `single_device`, the page is skipped, except for `remove`: the user confirms
a removal on the page, also of the only device. The other actions need no device and show no device page. The
Integration API cannot show a field depending on another one, so the menu cannot ask for a device only for some actions.
A device that needs the user, such as a TV that rejected the pairing, is listed as `! <name> (<id>): <reason>` when
`DeviceSetup::attention` returns a reason for it, and an own action for a device preselects the first such device.

With `with_log_level`, the menu of the advanced setup has the action `log_level` as its last entry. It shows a page
with the field `uc.log_level`, where the user overrides the log level of the driver or sets it back. It needs no device.

**The advanced setup.** The checkbox `uc.expert` on the intro page chooses it, for a first and a later setup. Besides the
advanced page and the menu entries above, the driver learns the choice in every call where it could show more:

| Where | How |
|---|---|
| `settings_form` | `SettingsContext::expert()`: return more fields, or a page only then |
| `search_form` | `SearchContext::expert()` |
| `pair` and `action` | `SetupUi::expert()`: ask more in the conversation |
| `discover` | `Search::expert()` |

`configure` is offered if a configured device has a settings form in this setup: a device with settings only in the
advanced setup has nothing to configure in a normal one.

The steps are logged at debug level with their name and the id of their page: `menu`, `device`, `advanced`, `search`,
`address`, `discover`, `not_found`, `choice`, `pair`, `settings.<page>`, `action`, `backup`, `restore`, `log_level`
and `store`. A step without a page, such as `advanced` in a normal setup, is logged as well.

## Three kinds of page

| Kind | Pages | Built by | Shown, shown again and aborted by |
|---|---|---|---|
| Library page | menu, device, advanced, address, no device found, choice, backup, restore, log level | the library; the driver adds fields with `choice_field` | the library |
| Declared page | the pre-search page, and the settings pages named in `SETTINGS_PAGES` | the driver: `search_form` returns the pre-search form, whose values reach `discover`; `settings_form` returns a settings form, `apply_settings` takes the values | the library |
| Conversation | the pages of `pair` and `action` | the driver, through `SetupUi` | the driver, through `SetupUi` |

A declared page is a form in and values out: the library shows it, shows it again when the values are rejected, and
handles the abort. A pairing is a conversation, because a session with the device spans its pages: a PIN, a
confirmation on the device, a wait for the device.

## The rules

- **The library stores, the driver never stores.** The devices are stored in the step `store`, after the last page,
  and only if the setup was not aborted. The running driver learns of them from `DeviceStore::changes`, as
  [`devices.rs`](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/crates/ucr-integration/examples/devices.rs) shows.
- **The driver holds a `SetupUi` only in a conversation:** in `pair` and `action`. `discover` gets a `Search` and shows
  no page. `search_form` and `settings_form` are plain functions without I/O; the library also calls it to know whether the menu offers
  `configure`. `apply_settings` shows no page.
- **The library drops the call when the setup is aborted:** `discover`, `pair`, `apply_settings` and `action`. Do not
  catch the abort; end what has to end in a `Drop`.
- **Invalid input shows a page again where the library owns the page.** An error of the kind `InvalidInput` from
  `discover` shows the pre-search or the address page again with its message, and from `apply_settings` the same
  settings page. Any other
  error ends the setup. In a conversation, the driver shows its page again itself, with `SetupUi::ask_again` or
  `Confirmation::error`.
- **The id of a device is its identity.** `Candidate::new` takes the id the device will have when it is stored
  (`DeviceConfig::id`). A device found twice with the same id is left out with a warning. When the user adds a device,
  devices that are configured already are left out of the choice, and a paired device that is configured already is
  refused with an error that names it. A device with several ids, or one whose id changes with a firmware update,
  implements `DeviceConfig::matches` to know each of its ids. A device that `pair`, `apply_settings` or `action`
  returns with the id of another configured device is refused as already configured.
- **The values of earlier pages are kept.** `Search::values` has the values of the intro page and of the pre-search or
  the address page; `SetupUi::answers` also those of the choice page. A later page wins for the same id. In an action,
  `answers` has the values of the intro page.
