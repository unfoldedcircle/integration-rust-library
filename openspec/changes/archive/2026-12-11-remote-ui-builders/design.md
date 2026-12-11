# Design

## Context

Current State Analysis, measured at commit `3ad4227` (`feat/tls`):

- `Entity<Remote>::with_button_mapping` and `with_user_interface` take a `serde_json::Value`
  and store it unchecked (`src/entity/remote.rs:70`, `src/entity/remote.rs:78`).
  `with_simple_commands` is not checked either (`src/entity/remote.rs:58`).
- The only check of an entity definition is that its id is not empty
  (`src/entity/handle.rs:100`); `EntityKind` has no hook for a kind to check more.
- The Integration API defines the structures in the schemas `DeviceButtonMapping`,
  `EntityCommand`, `UserInterface`, `UserInterfacePage`, `UserInterfaceItem`,
  `UserInterfaceItemToggle` and `UserInterfacePageBackground`; `uc_api` has no types for them.

## Goals / Non-Goals

**Goals:** builders that read like the page they describe; mistakes reported to the driver
developer at start, with a message that names the place.

**Non-Goals:** widgets bound to other entities; a check that an icon or a background image
exists on the Remote (the driver cannot know); layout help such as automatic placement.

## Decisions

### Public API (`ucr_integration::entity::ui`)

```rust
pub struct UiCommand;        // simple(name), on(), off(), toggle(), send(name), send_sequence([..])
                             // .repeat(u32) .delay(Duration) .hold(Duration); From<&str>, From<String>
pub enum PhysicalButton { Back, Home, Voice, VolumeUp, .., Power, Stop, Record, Menu }  // non-exhaustive
pub struct ButtonMapping;    // new(button) .short_press(cmd) .long_press(cmd)
pub struct UserInterface;    // new() .page(Page) .background(Background)
pub struct Page;             // new(id, name) .grid(w, h) .item(Item) .background(Background)
pub struct Item;             // text(..) icon(..) numpad() toggle(Toggle); .command(cmd) .at(x, y) .size(w, h)
pub struct Toggle;           // new() .label(..) .entity_name_as_label() .icon(..) .label_on_top()
pub struct Background;       // new(image) .scale(..) .align(..) .dim(percent)

impl Entity<Remote> {
    pub fn with_button_mapping(self, mapping: impl IntoIterator<Item = ButtonMapping>) -> Self;  // was Value
    pub fn with_user_interface(self, user_interface: UserInterface) -> Self;                     // was Value
}
```

```rust
Remote::entity("remote.projector", "Projector")
    .with_simple_commands(["MENU", "LENS_MEMORY_1"])
    .with_button_mapping([ButtonMapping::new(PhysicalButton::Menu).short_press("MENU")])
    .with_user_interface(UserInterface::new().page(
        Page::new("lens", "Lens").item(Item::text("Cinema").command("LENS_MEMORY_1").size(2, 1)),
    ));
```

Breaking for the two setters, which exist only on the unreleased `main`.

- **The builders stay infallible; the check runs when the entity is added or redefined.**
  Whether a command exists depends on the features and the simple commands, which may be set
  after the pages in the builder chain. Checking the finished definition is independent of the
  order, keeps the chain free of `?`, and reports through the existing
  `Error::InvalidEntity`.
- **A hook on `EntityKind`**, `validate(features, options)`, hidden and with a default that
  accepts everything. Only `Remote` implements it. It reads the options back from the JSON of
  the definition, so JSON a driver read from a file passes the same check.
- **`Serialize` and `Deserialize` on the types** replace the JSON setters: a driver that ships
  a file reads it into `UserInterface`.
- **Entity commands are written with the `remote.` prefix**, the form the Remote stores, and a
  sequence as text with commas, as in the examples of the entity documentation. The check
  accepts both forms of each when it reads JSON.
- **A command by name is not checked against the simple commands** when it is sent with
  `send`: the API allows free text there. Used directly as a command id it must be listed.
- **`PhysicalButton` is an enum.** A misspelled button is a compile error; a new button of a
  future Remote needs a library release, or JSON.

Bounds: a grid is at most 8 x 12 cells, a command name 20 characters, a background image
identifier 255 bytes, dimming 80 percent. All from the API documentation.

## Risks / Trade-offs

- [The Remote accepts something the check refuses] → the checks follow the documented rules
  only; where the documentation is silent (number pad size, icon names) nothing is checked.
- [A valid definition of a newer API is refused, for example a new item type in JSON] → it
  fails to deserialize with a message that names the value. The types are extended with the
  API; until then the driver cannot use the new part. Accepted over passing unknown JSON
  through unchecked.
- [Simple commands are now checked, which they were not] → a driver with an invalid name gets
  an error at start instead of a command the Remote drops.

## Migration Plan

Code written against `main` that passed JSON to the two setters reads it with
`serde_json::from_value` first. Verification target: unit tests for the JSON of the builders
against the examples of the entity documentation, for reading JSON, and for every check; one
end-to-end test for adding, redefining and what a Remote receives. Default features.

## Open Questions

None.
