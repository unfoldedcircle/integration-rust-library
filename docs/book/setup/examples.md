# The examples

Each example simulates its devices in the process: no hardware is needed. Run one, register it in the Remote as an
external integration with the URL `ws://<address of this computer>:<port>`, and start its setup. Each has its own port,
so several can run at once. Its intro page says what it shows and has the checkbox of the advanced setup, and its texts are in
[`examples/locales`](https://github.com/unfoldedcircle/integration-rust-sdk/tree/main/crates/ucr-integration/examples/locales), in English and German.

| Example | Port | Shows |
|---|---|---|
| [`setup_tv`](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/crates/ucr-integration/examples/setup_tv.rs) | 9101 | the smallest standard flow: one device, a pre-search page, no pairing, one settings page |
| [`setup_media`](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/crates/ucr-integration/examples/setup_media.rs) | 9102 | a pairing that is a conversation, a choice field, an own action for a device |
| [`setup_hub`](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/crates/ucr-integration/examples/setup_hub.rs) | 9103 | several devices at once, a page that moves on by itself, own actions, backup and log level pages |
| [`setup_receiver`](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/crates/ucr-integration/examples/setup_receiver.rs) | 9104 | several settings pages with validation, `configure`, unit tests of the declared pages |
| [`setup`](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/crates/ucr-integration/examples/setup.rs) | 9095 | an own flow with a `SetupContext` |
| [`devices`](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/crates/ucr-integration/examples/devices.rs) | 9094 | the standard flow with a running driver that follows the stored devices |

```shell
cargo run --example setup_tv
```

## `setup_tv`: the smallest standard flow

A TV with a pre-shared key, one per driver. The imaginary TV is found in the network at 192.0.2.10; in the advanced
setup it answers at any IPv4 address the user enters. Its key is `0000`.

The flow has one device (`single_device`): the menu of a later setup has no `add` and no `remove`, no device page
follows an action, and a new setup replaces the TV. The catalog of the example words the note of the address page for
TVs:

```rust
let flow = DeviceSetupFlow::new(setup, tvs.clone())
    .single_device()
    // The catalog has its own note for the address page, `setup.devices.address.note`.
    .with_texts(&texts);
```

The search needs the key, so the driver has a pre-search page. On the address page of the advanced setup, its field
follows the address:

```rust
fn search_form(&self, _ctx: &SearchContext) -> Option<Form> {
    let texts = &self.texts;
    let key = Field::password("key", texts.text("search.key")).pattern("^[0-9]{4}$");
    Some(Form::new(texts.text("search.title")).field(key))
}
```

`discover` gets what the user entered. It rejects an address that is not one, and a wrong key, with an error of
invalid input: the library shows the address or the pre-search page again with the message, and the user corrects it:

```rust
// An error of invalid input shows the address or the pre-search page again with its
// message.
let address: Ipv4Addr = match search.address() {
    Some(address) => address
        .parse()
        .map_err(|_| SetupError::invalid_input(self.texts.text("error.not_an_address")))?,
    // A real driver searches the network with `search.discovery()`.
    None => Ipv4Addr::new(192, 0, 2, 10),
};
// The value of the pre-search page. A real driver asks the TV with it.
if search.values().get("key") != Some(KEY) {
    return Err(SetupError::invalid_input(
        self.texts.text("error.wrong_key"),
    ));
}
```

The TV found in the network is shown on the choice page; one at an entered address needs no choice page. The TV needs no pairing: `pair` returns it at once. The one
settings page is the default of `SETTINGS_PAGES`, `settings`; it follows the pairing, and the menu offers it as
`configure`:

```rust
async fn pair(&self, _ui: &mut SetupUi, tv: Tv) -> Result<Tv, SetupError> {
    // No pairing: the key was all the TV needs.
    Ok(tv)
}

fn settings_form(&self, _page: &str, tv: &Tv, _ctx: &SettingsContext) -> Option<Form> {
    let texts = &self.texts;
    // The pattern keeps the user from leaving the name empty.
    let name = Field::text("name", texts.text("settings.name"))
        .value(&tv.name)
        .pattern(r".*\S.*");
    let wake = Field::checkbox("wake_on_lan", texts.text("settings.wake"), tv.wake_on_lan);
    let form = Form::new(texts.text("settings.title")).field(name);
    Some(form.field(wake))
}
```

## `setup_media`: a pairing that is a conversation

Media players that pair with a PIN and a confirmation on their screen, as the imaginary Foobar TV does. Two are found
in the network; the PIN is `1234`, and the imaginary user forgets to allow the Remote the first time.

The players are only found in the network, so the advanced setup offers no address (`without_address_entry`). The
setup starts with the choice of the found players. The choice page has an own checkbox, which `pair` reads from
`SetupUi::answers`:

```rust
let flow = DeviceSetupFlow::new(setup, players.clone())
    .without_address_entry()
    .choice_field(global_volume)
    // `SetupUi::text` reads the texts of the conversation from it.
    .with_texts(&texts);
```

`Found` is a type of its own: what the search knows of a player. `pair` turns it into the stored `Player`:

```rust
async fn pair(&self, ui: &mut SetupUi, found: Found) -> Result<Player, SetupError> {
    let credentials = pair_player(ui, &found).await?;
    Ok(Player {
        id: found.id,
        name: found.name,
        address: found.address,
        credentials,
        // The own field of the choice page.
        global_volume: ui.answers().checked("global_volume"),
    })
}
```

The conversation has three pages. A wrong PIN shows the form again with `ask_again`; the Remote keeps what the user
entered. After three wrong PINs the setup ends with an authorization error. The confirmation is shown again with an
error until the player has seen the user allow it. The last page moves on by itself when the player has stored the
pairing (`wait_for`):

```rust
let mut input = ui.ask(form).await?;
let mut tries = 1;
while !pairing.pin_is_right(input.text("pin")?) {
    if tries == TRIES {
        return Err(SetupError::authorization(ui.text("pin.too_many")));
    }
    tries += 1;
    // The same form again, with the message. The Remote keeps what the user entered.
    input = ui.ask_again(ui.text("pin.wrong")).await?;
}

// The user allows the Remote on the screen of the player, then continues. Until the
// player has seen it, the same page again with an error.
let page = Confirmation::new(ui.text("allow.title"))
    .id("allow")
    .message(ui.format("allow.message", &name))
    .footer(ui.text("allow.footer"));
ui.confirm(page.clone()).await?;
while !pairing.allowed() {
    ui.confirm(page.clone().error(ui.text("allow.not_yet")))
        .await?;
}

// A page while the player stores the pairing: it moves on by itself.
let page = Confirmation::new(ui.text("finish.title"))
    .id("finish")
    .message(ui.format("finish.message", &name));
let credentials = ui.wait_for(page, pairing.finish()).await?;
```

The texts come from `SetupUi::text` and `SetupUi::format`: the catalog given with `with_texts`, laid over the one of
the library.

**Abort.** The player is in pairing mode while the value `pairing` lives. When the user aborts the setup, the library
drops the call of `pair`, and with it `pairing`, whose `Drop` ends the pairing mode. The driver does nothing else for
the abort.

The menu of a later setup has an own action for a player, which pairs it again. With several players, the user
chooses the player on the device page. The library stores the player it returns in place of the chosen one:

```rust
fn menu_actions(&self) -> Vec<MenuAction> {
    vec![MenuAction::for_device(
        "pair_again",
        self.texts.text("menu.pair_again"),
    )]
}
```

A driver that knows a player has to be paired again, because the player rejected its key, can mark it with
`attention`. The device page then shows the reason next to the player and preselects it for the action:

```rust
fn attention(&self, player: &Player) -> Option<Text> {
    let rejected = self.rejected.lock().unwrap().contains(player.id());
    rejected.then(|| self.texts.text("device.pair_again"))
}
```

## `setup_hub`: several hubs, a page that moves on by itself

Hubs that are linked with a button on the hub, as the imaginary Acme Hub is. Two are found in the network, any other
by its IP address in the advanced setup. The imaginary user presses the link button too late the first time.

The user can tick several hubs (`select_many`): each is linked and configured in turn, and all are stored in one
write. If one fails, none is stored. The menu of the advanced setup also offers the log level (`with_log_level`):

```rust
let flow = DeviceSetupFlow::new(HubSetup { texts }, hubs.clone())
    .select_many()
    // The menu of an advanced later setup also offers the log level, as its last action.
    .with_log_level(log);
```

Linking shows a page with a picture of the button while the driver asks the hub for a key. The page moves on by itself
when the hub gives one. When the hub saw no press, the same page is shown again with an error:

```rust
let mut page = Confirmation::new(self.texts.text("link.title"))
    .id("link")
    .message(self.texts.format("link.message", &name))
    .image(LINK_BUTTON);
for attempt in 1..=TRIES {
    // The page is shown while the driver asks the hub for a key.
    match ui.wait_for(page.clone(), request_key(hub, attempt)).await? {
        Some(key) => return Ok(key),
        None => page = page.error(self.texts.text("link.not_pressed")),
    }
}
Err(SetupError::timeout(self.texts.text("link.timeout")))
```

If the user selects *Next* before the hub gave a key, the Remote waits for the next page as after any page.

The settings page has a number with a range and a unit, a dropdown with the stored value selected, and a checkbox. The
menu has two own actions: one for a hub, chosen on the device page, which links it again and changes it, and one
without a hub, which shows no device page and changes nothing:

```rust
fn menu_actions(&self) -> Vec<MenuAction> {
    vec![
        MenuAction::for_device("link_again", self.texts.text("menu.link_again")),
        MenuAction::new("search_lights", self.texts.text("menu.search_lights")),
    ]
}
```

An action returns the device to store, or `None` to store nothing. An action without a device that returns one adds
it, or replaces the device with its id.

## `setup_receiver`: several settings pages

AV receivers that need no pairing. Two are found in the network, any other by its IP address in the advanced setup. Their settings are two
declared pages:

```rust
const SETTINGS_PAGES: &'static [&'static str] = &["connection", "zones"];
```

`settings_form` builds a page from the receiver as the earlier pages left it, or returns `None` to skip it. The page
`zones` is only for a receiver with more than one zone. `SettingsContext::is_new()` is `true` after the pairing and
`false` when the user configures the receiver from the menu; then the page `connection` also has the address:

```rust
"connection" => {
    let mut form = Form::new(texts.text("connection.title"));
    // A new receiver was just found at its address; a configured one may have
    // moved.
    if !ctx.is_new() {
        let address = Field::text("address", texts.text("connection.address"))
            .value(receiver.address.to_string());
        form = form.field(address);
    }
```

`apply_settings` returns the receiver with the values of the page. An error of invalid input shows the same page again
with the message; the Remote keeps what the user entered. `InputValues::parse` returns such an error for a value that
cannot be parsed, and the example adds a check that the page cannot do:

```rust
if input.get("address").is_some() {
    receiver.address = input.parse("address")?;
}
receiver.volume_step = input.parse("volume_step")?;
let startup: u8 = input.parse("startup_volume")?;
let max: u8 = input.parse("max_volume")?;
// A check the page cannot do: the same page again, with the message.
if startup > max {
    let args = Args::new().with("max", max);
    let message = self.texts.format("connection.too_loud", &args);
    return Err(SetupError::invalid_input(message));
}
```

The page `zones` has a text field per zone, `zone.0`, `zone.1` and so on; `InputValues::iter` reads them all.

Declared pages are plain functions, so they are tested without a Remote. `InputValues` can be collected from pairs of
field id and value. Run the tests with `cargo test --example setup_receiver`:

```rust
#[tokio::test]
async fn a_startup_volume_above_the_maximum_is_rejected() {
    let input: InputValues = [
        ("volume_step", "1.5"),
        ("startup_volume", "60"),
        ("max_volume", "50"),
    ]
    .into_iter()
    .collect();
    let error = setup()
        .apply_settings("connection", living_room(), &input)
        .await
        .unwrap_err();
    assert_eq!(error.kind(), SetupErrorKind::InvalidInput);
}
```

## `setup`: an own flow

A flow of its own is an `async fn` that takes a `SetupContext` and reads top to bottom. The example asks for an
address, shows a page while it connects, asks for a PIN until it is right (`0815`), and asks for a confirmation:

```rust
// Work while a page is shown: the page moves on by itself when the work is done.
let address_arg = Args::new().with("address", address.as_str());
let connecting = Confirmation::new(texts.text("connect.title"))
    .message(texts.format("connect.message", &address_arg));
ctx.wait_for(connecting, connect(&address)).await?;
```

```rust
let mut input = ctx.ask(pairing.clone()).await?;
while input.text("pin")? != PIN {
    input = ctx
        .ask_again(pairing.clone(), texts.text("pairing.wrong_pin"))
        .await?;
}
```

A closure gives the flow what it needs: `.setup(move |ctx| setup(ctx, texts.clone()))`. An own flow stores its
configuration itself, with `config::ConfigStore` for example, and only if the setup was not aborted
(`SetupContext::is_aborted`).

## Feature and example

| Feature | Example |
|---|---|
| A static intro page, `DriverMetadata::with_setup_form` | all |
| The checkbox of the advanced setup, `DeviceSetupFlow::advanced_field` | every standard flow |
| `DeviceSetupFlow::single_device` | `setup_tv` |
| The address page of the advanced setup, `Search::address` | `setup_tv`, `setup_hub`, `setup_receiver`, `devices` |
| A pre-search page, `DeviceSetup::search_form`, `Search::values` | `setup_tv` |
| A rejected address or key: the address or the pre-search page again | `setup_tv` |
| `DeviceSetupFlow::without_address_entry` | `setup_media` |
| `DeviceSetupFlow::choice_field`, `SetupUi::answers` | `setup_media` |
| `DeviceSetupFlow::select_many` | `setup_hub` |
| `DeviceSetupFlow::with_texts`, `SetupUi::text`, `SetupUi::format` | `setup_media` (`with_texts` also `setup_tv`) |
| `DeviceSetupFlow::with_log_level`, the log level action | `setup_hub`, `devices` |
| `LogHandle::with_driver_targets`: debug for the driver only | `setup_hub` |
| `SettingsContext::expert`, a page only in the advanced setup | `devices` |
| The backup and the restore page | the menu of the advanced setup of every standard flow |
| `DeviceSetup::Found` of its own type | `setup_media`, `setup_hub` |
| `pair` without pages | `setup_tv`, `setup_receiver` |
| `SetupUi::ask`, `SetupUi::ask_again` | `setup_media` |
| `SetupUi::confirm`, `Confirmation::error` | `setup_media` |
| `SetupUi::wait_for` | `setup_media`, `setup_hub`, `devices` |
| `Confirmation::error` with `wait_for`, `Confirmation::image` | `setup_hub` |
| `Form::id`, `Confirmation::id` | `setup_media`, `setup_hub` |
| Abort: a value that ends the pairing mode on `Drop` | `setup_media` |
| `SETTINGS_PAGES` with one page (the default) | `setup_tv`, `setup_hub` |
| `SETTINGS_PAGES` with several pages, a page skipped, `SettingsContext::is_new` | `setup_receiver` |
| `apply_settings` that rejects values | `setup_receiver`, `devices` |
| `configure` in the menu | `setup_tv`, `setup_hub`, `setup_receiver` |
| `MenuAction::for_device`, an action that changes the device | `setup_media`, `setup_hub` |
| `MenuAction::new`, an action that changes nothing | `setup_hub` |
| `InputValues::get`, `text`, `parse`, `checked` | `setup_tv`, `setup_hub`, `setup_receiver` |
| `InputValues::iter` | `setup_receiver` |
| `InputValues` from pairs (`FromIterator`), unit tests of declared pages | `setup_receiver` |
| `SetupError::invalid_input`, `authorization`, `timeout`, `not_supported` | `setup_tv`, `setup_media`, `setup_hub` |
| Fields: `text` with `value` and `pattern`, `password`, `number` with `min`, `max`, `steps`, `decimals`, `unit`, `checkbox`, `dropdown` with `selected`, `label` | `setup_tv`, `setup_hub`, `setup_receiver` |
| An own flow: `SetupContext::ask`, `ask_again`, `confirm`, `wait_for`, `reconfigure`, `language` | `setup` |
| The running driver follows the stored devices, `DeviceStore::changes` | `devices` |
| `SetupContext::aborted`, `abort_signal`, `is_aborted`; `Field::textarea` | the rustdoc of these items |
| `Search::discovery`, `SetupUi::discovery`, `SetupContext::discovery` | the rustdoc of the module `discovery`; the examples have no devices in the network |
