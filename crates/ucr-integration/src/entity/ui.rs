//! The button mapping and the user interface pages a [`Remote`](super::Remote) entity proposes.
//!
//! A remote entity can tell the Remote which commands its physical buttons send and which
//! pages of on-screen buttons it shows. The Remote applies both once, when the user configures
//! the entity, and the user can change them afterwards.
//!
//! ```
//! use ucr_integration::entity::ui::{ButtonMapping, Item, Page, PhysicalButton, UiCommand, UserInterface};
//! use ucr_integration::entity::{Remote, RemoteFeature};
//!
//! let projector = Remote::entity("remote.projector", "Projector")
//!     .with_features([RemoteFeature::SendCmd, RemoteFeature::OnOff])
//!     .with_simple_commands(["MENU", "CURSOR_ENTER", "LENS_MEMORY_1", "LENS_MEMORY_2"])
//!     .with_button_mapping([
//!         ButtonMapping::new(PhysicalButton::DpadMiddle)
//!             .short_press("CURSOR_ENTER")
//!             .long_press("MENU"),
//!         ButtonMapping::new(PhysicalButton::Power).short_press(UiCommand::off()),
//!     ])
//!     .with_user_interface(
//!         UserInterface::new().page(
//!             Page::new("lens", "Lens")
//!                 .item(Item::text("Cinema").command("LENS_MEMORY_1").at(0, 0).size(2, 1))
//!                 .item(Item::text("TV").command("LENS_MEMORY_2").at(2, 0).size(2, 1))
//!                 .item(Item::icon("uc:menu").command("MENU").at(0, 1)),
//!         ),
//!     );
//! ```
//!
//! The library checks both when the entity is added to the driver: a command that the entity
//! does not have, an item outside the grid of its page or on top of another item, and similar
//! mistakes are reported as [`Error::InvalidEntity`](crate::Error::InvalidEntity) instead of
//! being dropped by the Remote.
//!
//! The types can be read from JSON in the format of the Integration API with `serde`, for a
//! driver that ships its pages as a file.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::remote::{MAX_MILLIS, MAX_REPEAT};
use super::rules;

/// A command of the remote entity, sent by a physical button or an item of a page.
///
/// A text converts into the simple command of that name, so `"MENU"` can be given wherever a
/// command is expected.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UiCommand {
    pub(crate) cmd_id: String,
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub(crate) params: Map<String, Value>,
}

impl UiCommand {
    fn new(cmd_id: impl Into<String>) -> Self {
        Self {
            cmd_id: cmd_id.into(),
            params: Map::new(),
        }
    }

    /// One of the simple commands of the entity, see
    /// [`with_simple_commands`](super::Entity::with_simple_commands). The handler receives it as
    /// [`RemoteCommand::Send`](super::RemoteCommand::Send).
    pub fn simple(name: impl Into<String>) -> Self {
        Self::new(name)
    }

    /// Turn the device on. The entity needs the feature `OnOff`.
    pub fn on() -> Self {
        Self::new("remote.on")
    }

    /// Turn the device off. The entity needs the feature `OnOff`.
    pub fn off() -> Self {
        Self::new("remote.off")
    }

    /// Toggle the power of the device. The entity needs the feature `Toggle`.
    pub fn toggle() -> Self {
        Self::new("remote.toggle")
    }

    /// Send a command by name, which need not be one of the simple commands, with
    /// [`repeat`](Self::repeat), [`delay`](Self::delay) or [`hold`](Self::hold) if needed.
    pub fn send(command: impl Into<String>) -> Self {
        let mut send = Self::new("remote.send_cmd");
        send.params.insert("command".into(), command.into().into());
        send
    }

    /// Send several commands, one after the other.
    pub fn send_sequence<S: Into<String>>(commands: impl IntoIterator<Item = S>) -> Self {
        let commands: Vec<String> = commands.into_iter().map(Into::into).collect();
        let mut send = Self::new("remote.send_cmd_sequence");
        // A text with commas is the form the Remote stores a sequence in. It sends the command
        // with the sequence as an array, which the command parser takes.
        send.params
            .insert("sequence".into(), commands.join(",").into());
        send
    }

    /// Sets how many times a command is sent, from 0 to 100; 0 is sent once, like 1. For
    /// [`send`](Self::send) and [`send_sequence`](Self::send_sequence).
    #[must_use]
    pub fn repeat(mut self, times: u32) -> Self {
        self.params.insert("repeat".into(), times.into());
        self
    }

    /// Sets the pause between repetitions, or between the commands of a sequence, at most 10
    /// seconds. Without it the driver picks a pause that suits the device.
    #[must_use]
    pub fn delay(mut self, delay: Duration) -> Self {
        self.params.insert("delay".into(), millis(delay).into());
        self
    }

    /// Sets how long a command is held before it is released, for a long press on the device,
    /// at most 10 seconds.
    #[must_use]
    pub fn hold(mut self, hold: Duration) -> Self {
        self.params.insert("hold".into(), millis(hold).into());
        self
    }
}

fn millis(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

impl From<&str> for UiCommand {
    fn from(name: &str) -> Self {
        Self::simple(name)
    }
}

impl From<String> for UiCommand {
    fn from(name: String) -> Self {
        Self::simple(name)
    }
}

/// A physical button of the Remote. Not every model has all of them: the colour buttons are
/// on the Remote Two, `Stop`, `Record` and `Menu` on the Remote 3.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[non_exhaustive]
#[allow(missing_docs)] // The names say it.
pub enum PhysicalButton {
    Back,
    Home,
    Voice,
    VolumeUp,
    VolumeDown,
    Mute,
    DpadUp,
    DpadDown,
    DpadLeft,
    DpadRight,
    DpadMiddle,
    Green,
    Yellow,
    Red,
    Blue,
    ChannelUp,
    ChannelDown,
    Prev,
    Play,
    Next,
    Power,
    Stop,
    Record,
    Menu,
}

/// What one physical button sends when it is pressed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ButtonMapping {
    pub(crate) button: PhysicalButton,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) short_press: Option<UiCommand>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) long_press: Option<UiCommand>,
}

impl ButtonMapping {
    /// A mapping for `button`. Give it a command for a short press, a long press, or both.
    pub fn new(button: PhysicalButton) -> Self {
        Self {
            button,
            short_press: None,
            long_press: None,
        }
    }

    /// Sets the command of a short press.
    #[must_use]
    pub fn short_press(mut self, command: impl Into<UiCommand>) -> Self {
        self.short_press = Some(command.into());
        self
    }

    /// Sets the command of a long press.
    #[must_use]
    pub fn long_press(mut self, command: impl Into<UiCommand>) -> Self {
        self.long_press = Some(command.into());
        self
    }
}

/// The pages of on-screen buttons of a remote entity.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct UserInterface {
    #[serde(default)]
    pub(crate) pages: Vec<Page>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) background: Option<Background>,
}

impl UserInterface {
    /// A user interface without pages.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a page after the ones added before.
    #[must_use]
    pub fn page(mut self, page: Page) -> Self {
        self.pages.push(page);
        self
    }

    /// Sets the background of the pages that have none of their own. Older Remotes ignore it.
    #[must_use]
    pub fn background(mut self, background: Background) -> Self {
        self.background = Some(background);
        self
    }
}

/// One page: a grid with items in it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Page {
    pub(crate) page_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) name: Option<String>,
    pub(crate) grid: Grid,
    #[serde(default)]
    pub(crate) items: Vec<Item>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) background: Option<Background>,
}

/// The size of the grid of a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Grid {
    pub(crate) width: u32,
    pub(crate) height: u32,
}

impl Page {
    /// A page with a grid 4 cells wide and 6 cells high, the default of the Remote. `id`
    /// identifies the page in the entity.
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            page_id: id.into(),
            name: Some(name.into()),
            grid: Grid {
                width: 4,
                height: 6,
            },
            items: Vec::new(),
            background: None,
        }
    }

    /// Sets the size of the grid, up to 8 cells wide and 12 cells high.
    #[must_use]
    pub fn grid(mut self, width: u32, height: u32) -> Self {
        self.grid = Grid { width, height };
        self
    }

    /// Adds an item.
    #[must_use]
    pub fn item(mut self, item: Item) -> Self {
        self.items.push(item);
        self
    }

    /// Sets the background image of the page. Older Remotes ignore it.
    #[must_use]
    pub fn background(mut self, background: Background) -> Self {
        self.background = Some(background);
        self
    }
}

/// An item of a page: a text or icon button, a number pad or a power switch.
///
/// An item is placed with [`at`](Self::at) and is one cell large unless [`size`](Self::size)
/// says otherwise.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    #[serde(rename = "type")]
    pub(crate) kind: ItemKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) toggle: Option<ToggleOptions>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) command: Option<UiCommand>,
    pub(crate) location: Location,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) size: Option<Size>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ItemKind {
    Icon,
    Text,
    Numpad,
    Toggle,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Location {
    pub(crate) x: u32,
    pub(crate) y: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Size {
    #[serde(default = "one")]
    pub(crate) width: u32,
    #[serde(default = "one")]
    pub(crate) height: u32,
}

fn one() -> u32 {
    1
}

/// The `toggle` object of a power switch as the Integration API has it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ToggleOptions {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) feature: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) show_name: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) label_position: Option<String>,
}

impl Item {
    fn new(kind: ItemKind) -> Self {
        Self {
            kind,
            icon: None,
            text: None,
            toggle: None,
            command: None,
            location: Location::default(),
            size: None,
        }
    }

    /// A button with a text. Without a [`command`](Self::command) it is a label.
    pub fn text(text: impl Into<String>) -> Self {
        let mut item = Self::new(ItemKind::Text);
        item.text = Some(text.into());
        item
    }

    /// A button with an icon: `uc:` and the name of an icon of the Remote, or `custom:` and
    /// the name of an icon the user uploaded. Without a [`command`](Self::command) it is a
    /// picture.
    pub fn icon(icon: impl Into<String>) -> Self {
        let mut item = Self::new(ItemKind::Icon);
        item.icon = Some(icon.into());
        item
    }

    /// A number pad, which sends the digit commands.
    pub fn numpad() -> Self {
        Self::new(ItemKind::Numpad)
    }

    /// A power switch for the entity itself: it shows the state of the entity and turns the
    /// device on and off. The entity needs the feature `OnOff`. Remotes with a firmware older
    /// than 2.15.0 do not show it.
    pub fn toggle(toggle: Toggle) -> Self {
        let mut item = Self::new(ItemKind::Toggle);
        item.text = toggle.label;
        item.icon = toggle.icon;
        item.toggle = Some(ToggleOptions {
            feature: None,
            show_name: toggle.entity_name,
            label_position: toggle.label_on_top.then(|| "top".to_owned()),
        });
        item
    }

    /// Sets the command the button sends. For text and icon items.
    #[must_use]
    pub fn command(mut self, command: impl Into<UiCommand>) -> Self {
        self.command = Some(command.into());
        self
    }

    /// Places the item: the column and the row of its top left cell, counted from 0.
    #[must_use]
    pub fn at(mut self, x: u32, y: u32) -> Self {
        self.location = Location { x, y };
        self
    }

    /// Sets how many cells wide and high the item is.
    #[must_use]
    pub fn size(mut self, width: u32, height: u32) -> Self {
        self.size = Some(Size { width, height });
        self
    }
}

/// The settings of a power switch, see [`Item::toggle`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Toggle {
    label: Option<String>,
    icon: Option<String>,
    entity_name: bool,
    label_on_top: bool,
}

impl Toggle {
    /// A switch without a label.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the label of the switch.
    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Uses the name of the entity as the label.
    #[must_use]
    pub fn entity_name_as_label(mut self) -> Self {
        self.entity_name = true;
        self
    }

    /// Sets an icon that is shown left of the label, in the form [`Item::icon`] takes.
    #[must_use]
    pub fn icon(mut self, icon: impl Into<String>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    /// Shows the label above the switch instead of left of it.
    #[must_use]
    pub fn label_on_top(mut self) -> Self {
        self.label_on_top = true;
        self
    }
}

/// A background image of a page. The image is one the user uploaded to the Remote; a driver
/// cannot upload one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Background {
    pub(crate) image: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) scale: Option<BackgroundScale>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) align: Option<BackgroundAlign>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) dim: Option<u32>,
}

impl Background {
    /// A background with the given image: `custom:` and the name of the image on the Remote,
    /// for example `custom:living_room.jpg`.
    pub fn new(image: impl Into<String>) -> Self {
        Self {
            image: image.into(),
            scale: None,
            align: None,
            dim: None,
        }
    }

    /// Sets how the image is fitted to the screen. The default is [`BackgroundScale::Fill`].
    #[must_use]
    pub fn scale(mut self, scale: BackgroundScale) -> Self {
        self.scale = Some(scale);
        self
    }

    /// Sets the vertical position of the image. The default is [`BackgroundAlign::Center`].
    #[must_use]
    pub fn align(mut self, align: BackgroundAlign) -> Self {
        self.align = Some(align);
        self
    }

    /// Sets how much the image is darkened so that the items stay readable, in percent from 0
    /// to 80. The default is 40.
    #[must_use]
    pub fn dim(mut self, percent: u32) -> Self {
        self.dim = Some(percent);
        self
    }
}

/// How a background image is fitted to the screen. Its aspect ratio is always kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum BackgroundScale {
    /// The image covers the whole screen; what is outside is cut off.
    Fill,
    /// The whole image is shown; the rest of the screen is black.
    Fit,
    /// The image is shown in its original size.
    None,
}

/// The vertical position of a background image.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum BackgroundAlign {
    /// The top of the image is at the top of the screen.
    Top,
    /// The image is centered.
    Center,
    /// The bottom of the image is at the bottom of the screen.
    Bottom,
}

/// The widest and the highest grid a page can have.
const MAX_GRID: (u32, u32) = (8, 12);
/// The longest image identifier of a background.
const MAX_IMAGE: usize = 255;
/// The strongest darkening of a background, in percent.
const MAX_DIM: u32 = 80;
/// The commands of the entity itself, which a simple command cannot be named after.
const ENTITY_COMMANDS: [&str; 5] = ["on", "off", "toggle", "send_cmd", "send_cmd_sequence"];

/// What the commands of a button or an item are checked against.
struct Commands<'a> {
    simple: &'a [String],
    on_off: bool,
    toggle: bool,
}

/// Checks the simple commands, the button mapping and the user interface in the options of a
/// remote entity with the given features. The error names the first problem.
pub(crate) fn check(features: &[String], options: &Map<String, Value>) -> Result<(), String> {
    let simple: Vec<String> = read(options, "simple_commands")?.unwrap_or_default();
    for name in &simple {
        check_name(name).map_err(|problem| format!("simple command `{name}` {problem}"))?;
    }
    rules::warn_long_names("simple commands", simple.iter().map(String::as_str));
    let has = |feature: &str| features.iter().any(|f| f == feature);
    let commands = Commands {
        simple: &simple,
        on_off: has("on_off"),
        toggle: has("toggle"),
    };

    let mapping: Vec<ButtonMapping> = read(options, "button_mapping")?.unwrap_or_default();
    for (index, button) in mapping.iter().enumerate() {
        let name = format!("button mapping: {:?}", button.button);
        if mapping[..index].iter().any(|b| b.button == button.button) {
            return Err(format!("{name} is mapped twice"));
        }
        if button.short_press.is_none() && button.long_press.is_none() {
            return Err(format!("{name} has no command"));
        }
        for command in button.short_press.iter().chain(&button.long_press) {
            commands
                .check(command)
                .map_err(|problem| format!("{name}: {problem}"))?;
        }
    }

    let Some(ui) = read::<UserInterface>(options, "user_interface")? else {
        return Ok(());
    };
    if let Some(background) = &ui.background {
        check_background(background).map_err(|problem| format!("user interface: {problem}"))?;
    }
    for (index, page) in ui.pages.iter().enumerate() {
        let name = format!("user interface: page `{}`", page.page_id);
        if page.page_id.is_empty() {
            return Err(format!("user interface: page {} has no id", index + 1));
        }
        if ui.pages[..index].iter().any(|p| p.page_id == page.page_id) {
            return Err(format!("{name} exists twice"));
        }
        check_page(page, &commands).map_err(|problem| format!("{name}: {problem}"))?;
    }
    Ok(())
}

/// Reads an option in its typed form. `None`: the entity does not have it.
fn read<T: serde::de::DeserializeOwned>(
    options: &Map<String, Value>,
    name: &str,
) -> Result<Option<T>, String> {
    let read = |value| T::deserialize(value).map_err(|error| format!("{name}: {error}"));
    options.get(name).map(read).transpose()
}

/// Checks the name of a command. The error continues a sentence that starts with the name.
fn check_name(name: &str) -> Result<(), &'static str> {
    if name.is_empty() {
        Err("is empty")
    } else if name.chars().count() > rules::MAX_COMMAND_NAME {
        Err("is longer than 60 characters")
    } else if name.chars().any(char::is_whitespace) {
        Err("contains whitespace")
    } else if ENTITY_COMMANDS.contains(&name) {
        Err("is the name of a command of the entity itself")
    } else {
        Ok(())
    }
}

impl Commands<'_> {
    /// Checks that the entity has the command and that its parameters fit.
    fn check(&self, command: &UiCommand) -> Result<(), String> {
        let id = command.cmd_id.as_str();
        let params = &command.params;
        let needs = |has: bool, feature: &str| {
            if !params.is_empty() {
                Err(format!("command `{id}` takes no parameters"))
            } else if !has {
                Err(format!("command `{id}` needs the feature `{feature}`"))
            } else {
                Ok(())
            }
        };
        let sent = |name: &str| {
            check_name(name)
                .map_err(|problem| format!("command `{id}`: the name `{name}` {problem}"))
        };
        match id.strip_prefix("remote.").unwrap_or(id) {
            "on" | "off" => needs(self.on_off, "on_off"),
            "toggle" => needs(self.toggle, "toggle"),
            "send_cmd" => {
                let Some(name) = params.get("command").and_then(Value::as_str) else {
                    return Err(format!("command `{id}` has no command name"));
                };
                sent(name)?;
                check_timing(id, params, "command")
            }
            "send_cmd_sequence" => {
                let names: Vec<&str> = match params.get("sequence") {
                    Some(Value::String(names)) => names.split(',').collect(),
                    Some(Value::Array(names)) => {
                        let names = names.iter().map(Value::as_str).collect::<Option<_>>();
                        names.ok_or_else(|| format!("command `{id}`: a name is not a text"))?
                    }
                    _ => return Err(format!("command `{id}` has no sequence")),
                };
                names.into_iter().try_for_each(sent)?;
                check_timing(id, params, "sequence")
            }
            _ if id.starts_with("remote.") => {
                Err(format!("`{id}` is not a command of a remote entity"))
            }
            name if !self.simple.iter().any(|simple| simple == name) => Err(format!(
                "`{name}` is not a simple command of the entity; add it to the simple commands \
                 or send it with `send_cmd`"
            )),
            _ if !params.is_empty() => Err(format!("simple command `{id}` takes no parameters")),
            _ => Ok(()),
        }
    }
}

/// Checks the parameters of a send command besides `subject`, which names what is sent.
fn check_timing(id: &str, params: &Map<String, Value>, subject: &str) -> Result<(), String> {
    for (name, value) in params {
        let valid = match name.as_str() {
            "repeat" => value
                .as_i64()
                .is_some_and(|times| (0..=MAX_REPEAT).contains(&times)),
            "delay" | "hold" => value
                .as_i64()
                .is_some_and(|ms| (0..=MAX_MILLIS).contains(&ms)),
            name if name == subject => true,
            _ => return Err(format!("command `{id}` has no parameter `{name}`")),
        };
        if !valid {
            return Err(format!("command `{id}`: `{name}` cannot be {value}"));
        }
    }
    Ok(())
}

fn check_icon(icon: &str) -> Result<(), String> {
    let name = icon.strip_prefix("uc:").or(icon.strip_prefix("custom:"));
    if name.is_some_and(|name| !name.is_empty()) {
        Ok(())
    } else {
        Err(format!(
            "the icon `{icon}` is neither `uc:<name>` nor `custom:<name>`"
        ))
    }
}

fn check_background(background: &Background) -> Result<(), String> {
    let image = &background.image;
    let name = image.strip_prefix("custom:");
    if name.is_none_or(str::is_empty) || image.len() > MAX_IMAGE {
        return Err(format!(
            "the background image `{image}` is not `custom:<name>`"
        ));
    }
    match background.dim {
        Some(dim) if dim > MAX_DIM => Err(format!(
            "the background is dimmed by {dim} percent, more than 80"
        )),
        _ => Ok(()),
    }
}

/// Checks the grid, the background and the items of a page.
fn check_page(page: &Page, commands: &Commands<'_>) -> Result<(), String> {
    let Grid { width, height } = page.grid;
    if !(1..=MAX_GRID.0).contains(&width) || !(1..=MAX_GRID.1).contains(&height) {
        return Err(format!(
            "the grid is {width} x {height}, not between 1 x 1 and 8 x 12"
        ));
    }
    if let Some(background) = &page.background {
        check_background(background)?;
    }
    // Which item covers a cell.
    let mut cells = vec![None; (width * height) as usize];
    for (index, item) in page.items.iter().enumerate() {
        let Location { x, y } = item.location;
        let size = item.size.unwrap_or(Size {
            width: 1,
            height: 1,
        });
        let name = format!("item {} at ({x}, {y})", index + 1);
        check_item(item, commands).map_err(|problem| format!("{name}: {problem}"))?;

        let fits = |at: u32, size: u32, grid: u32| {
            size >= 1 && at.checked_add(size).is_some_and(|end| end <= grid)
        };
        if !fits(x, size.width, width) || !fits(y, size.height, height) {
            return Err(format!(
                "{name} with the size {} x {} is outside the {width} x {height} grid",
                size.width, size.height
            ));
        }
        for cell_y in y..y + size.height {
            for cell_x in x..x + size.width {
                let cell = &mut cells[(cell_y * width + cell_x) as usize];
                if let Some(other) = cell.replace(index) {
                    return Err(format!("{name} overlaps item {}", other + 1));
                }
            }
        }
    }
    Ok(())
}

/// Checks what an item shows and sends.
fn check_item(item: &Item, commands: &Commands<'_>) -> Result<(), String> {
    match item.kind {
        ItemKind::Text if item.text.as_deref().is_none_or(str::is_empty) => {
            return Err("a text item has no text".into());
        }
        ItemKind::Icon => check_icon(item.icon.as_deref().unwrap_or_default())?,
        ItemKind::Toggle => {
            if !commands.on_off {
                return Err("a power switch needs the feature `on_off`".into());
            }
            if let Some(icon) = &item.icon {
                check_icon(icon)?;
            }
            let options = item.toggle.clone().unwrap_or_default();
            if options.feature.is_some_and(|feature| feature != "on_off") {
                return Err("a power switch is for the feature `on_off` only".into());
            }
            let position = options.label_position.as_deref();
            if !matches!(position, None | Some("left" | "top")) {
                return Err("the label of a power switch is `left` or `top`".into());
            }
        }
        ItemKind::Text | ItemKind::Numpad => {}
    }
    match (&item.command, item.kind) {
        (Some(command), ItemKind::Text | ItemKind::Icon) => commands.check(command),
        (Some(_), _) => Err("only text and icon items send a command".into()),
        (None, _) => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::entity::{Entity, Remote, RemoteFeature};

    /// What the check says about an entity.
    fn checked(entity: &Entity<Remote>) -> Result<(), String> {
        check(&entity.def.features, &entity.def.options)
    }

    fn remote() -> Entity<Remote> {
        Remote::entity("remote-1", "Remote")
            .with_features([RemoteFeature::SendCmd, RemoteFeature::OnOff])
            .with_simple_commands(["HOME", "MENU", "CURSOR_ENTER", "VOLUME_DOWN"])
    }

    /// The problem of a remote entity with one page of the given items.
    fn page_problem(items: impl IntoIterator<Item = Item>) -> String {
        let page = items
            .into_iter()
            .fold(Page::new("main", "Main"), Page::item);
        let entity = remote().with_user_interface(UserInterface::new().page(page));
        checked(&entity).expect_err("the page has a problem")
    }

    fn mapping_problem(command: UiCommand) -> String {
        let mapping = ButtonMapping::new(PhysicalButton::Red).short_press(command);
        let entity = remote().with_button_mapping([mapping]);
        checked(&entity).expect_err("the mapping has a problem")
    }

    #[test]
    fn a_button_mapping_has_the_documented_json() {
        let entity = remote().with_button_mapping([
            ButtonMapping::new(PhysicalButton::Power).short_press(UiCommand::off()),
            ButtonMapping::new(PhysicalButton::Red)
                .short_press(UiCommand::send("VOLUME_DOWN").repeat(10)),
            ButtonMapping::new(PhysicalButton::DpadMiddle)
                .short_press("CURSOR_ENTER")
                .long_press("MENU"),
            ButtonMapping::new(PhysicalButton::Blue).short_press(
                UiCommand::send_sequence(["HOME", "CURSOR_ENTER"])
                    .delay(Duration::from_millis(200))
                    .hold(Duration::from_millis(50)),
            ),
        ]);
        assert_eq!(
            entity.def.options["button_mapping"],
            json!([
                { "button": "POWER", "short_press": { "cmd_id": "remote.off" } },
                { "button": "RED", "short_press": {
                    "cmd_id": "remote.send_cmd",
                    "params": { "command": "VOLUME_DOWN", "repeat": 10 }
                } },
                { "button": "DPAD_MIDDLE",
                  "short_press": { "cmd_id": "CURSOR_ENTER" },
                  "long_press": { "cmd_id": "MENU" } },
                { "button": "BLUE", "short_press": {
                    "cmd_id": "remote.send_cmd_sequence",
                    "params": { "sequence": "HOME,CURSOR_ENTER", "delay": 200, "hold": 50 }
                } }
            ])
        );
        assert_eq!(checked(&entity), Ok(()));
    }

    #[test]
    fn a_user_interface_has_the_documented_json() {
        let background = Background::new("custom:living_room.jpg")
            .scale(BackgroundScale::Fit)
            .align(BackgroundAlign::Top)
            .dim(40);
        let page = Page::new("media", "Media")
            .grid(4, 6)
            .background(background)
            .item(Item::toggle(Toggle::new().label("Power").label_on_top()).size(2, 1))
            .item(Item::text("Home").command("HOME").at(0, 2).size(2, 1))
            .item(Item::icon("uc:menu").command("MENU").at(3, 5))
            .item(Item::numpad().at(0, 3).size(3, 3));
        let entity = remote().with_user_interface(
            UserInterface::new()
                .page(page)
                .background(Background::new("custom:default.png")),
        );
        assert_eq!(
            entity.def.options["user_interface"],
            json!({
                "pages": [{
                    "page_id": "media",
                    "name": "Media",
                    "grid": { "width": 4, "height": 6 },
                    "items": [
                        { "type": "toggle", "text": "Power", "toggle": { "label_position": "top" },
                          "location": { "x": 0, "y": 0 }, "size": { "width": 2, "height": 1 } },
                        { "type": "text", "text": "Home", "command": { "cmd_id": "HOME" },
                          "location": { "x": 0, "y": 2 }, "size": { "width": 2, "height": 1 } },
                        { "type": "icon", "icon": "uc:menu", "command": { "cmd_id": "MENU" },
                          "location": { "x": 3, "y": 5 } },
                        { "type": "numpad",
                          "location": { "x": 0, "y": 3 }, "size": { "width": 3, "height": 3 } }
                    ],
                    "background": {
                        "image": "custom:living_room.jpg", "scale": "fit", "align": "top", "dim": 40
                    }
                }],
                "background": { "image": "custom:default.png" }
            })
        );
        assert_eq!(checked(&entity), Ok(()));
    }

    #[test]
    fn pages_can_be_read_from_json() {
        let pages = json!({ "pages": [{
            "page_id": "main",
            "grid": { "width": 2, "height": 2 },
            "items": [
                { "type": "text", "text": "Home", "command": { "cmd_id": "HOME" }, "location": { "x": 1, "y": 1 } },
                { "type": "toggle", "toggle": {}, "location": { "x": 0, "y": 0 } }
            ]
        }] });
        let ui: UserInterface = serde_json::from_value(pages.clone()).unwrap();
        assert_eq!(
            ui.pages[0].items[0],
            Item::text("Home").command("HOME").at(1, 1)
        );
        assert_eq!(serde_json::to_value(&ui).unwrap(), pages);
        assert_eq!(checked(&remote().with_user_interface(ui)), Ok(()));
    }

    #[test]
    fn simple_command_names_are_checked() {
        for (name, problem) in [
            ("", "simple command `` is empty"),
            (
                "VOLUME UP",
                "simple command `VOLUME UP` contains whitespace",
            ),
            (
                "on",
                "simple command `on` is the name of a command of the entity itself",
            ),
            (
                &"A".repeat(61),
                &format!(
                    "simple command `{}` is longer than 60 characters",
                    "A".repeat(61)
                ),
            ),
        ] {
            let entity = Remote::entity("remote-1", "Remote").with_simple_commands([name]);
            assert_eq!(checked(&entity), Err(problem.to_owned()));
        }
        // Over 20 characters, the length the API states, with a warning.
        let entity = Remote::entity("remote-1", "Remote").with_simple_commands([
            "MODE_16/9",
            "ÄÖÜ",
            "EFFECT_SPEAKER_SELECTION_SURROUND_BACK_FRONT_HEIGHT",
        ]);
        assert_eq!(checked(&entity), Ok(()));
    }

    #[test]
    fn commands_are_checked_against_the_entity() {
        for (command, problem) in [
            (
                UiCommand::simple("GUIDE"),
                "`GUIDE` is not a simple command of the entity; add it to the simple commands or \
                 send it with `send_cmd`",
            ),
            (
                UiCommand::toggle(),
                "command `remote.toggle` needs the feature `toggle`",
            ),
            (
                UiCommand::on().repeat(2),
                "command `remote.on` takes no parameters",
            ),
            (
                UiCommand::simple("HOME").repeat(2),
                "simple command `HOME` takes no parameters",
            ),
            (
                UiCommand::send("A B"),
                "command `remote.send_cmd`: the name `A B` contains whitespace",
            ),
            (
                UiCommand::send("GUIDE").repeat(101),
                "command `remote.send_cmd`: `repeat` cannot be 101",
            ),
            (
                UiCommand::send_sequence(["HOME", ""]),
                "command `remote.send_cmd_sequence`: the name `` is empty",
            ),
            (
                UiCommand::simple("remote.learn"),
                "`remote.learn` is not a command of a remote entity",
            ),
        ] {
            assert_eq!(
                mapping_problem(command),
                format!("button mapping: Red: {problem}")
            );
        }

        // A command that is sent by name need not be a simple command.
        let free = ButtonMapping::new(PhysicalButton::Red).long_press(UiCommand::send("GUIDE"));
        assert_eq!(checked(&remote().with_button_mapping([free])), Ok(()));
    }

    #[test]
    fn a_button_is_mapped_once_and_to_a_command() {
        let home = || ButtonMapping::new(PhysicalButton::Home).short_press("HOME");
        let twice = remote().with_button_mapping([home(), home()]);
        assert_eq!(
            checked(&twice),
            Err("button mapping: Home is mapped twice".into())
        );
        let nothing = remote().with_button_mapping([ButtonMapping::new(PhysicalButton::Home)]);
        assert_eq!(
            checked(&nothing),
            Err("button mapping: Home has no command".into())
        );
    }

    #[test]
    fn items_are_checked_against_the_grid() {
        let page = |problem: &str| format!("user interface: page `main`: {problem}");
        assert_eq!(
            page_problem([Item::text("Home").at(3, 0).size(2, 1)]),
            page("item 1 at (3, 0) with the size 2 x 1 is outside the 4 x 6 grid")
        );
        assert_eq!(
            page_problem([Item::text("Home").at(0, 6)]),
            page("item 1 at (0, 6) with the size 1 x 1 is outside the 4 x 6 grid")
        );
        assert_eq!(
            page_problem([Item::text("Home").size(0, 1)]),
            page("item 1 at (0, 0) with the size 0 x 1 is outside the 4 x 6 grid")
        );
        assert_eq!(
            page_problem([Item::text("Home").at(u32::MAX, 0).size(2, 1)]),
            page("item 1 at (4294967295, 0) with the size 2 x 1 is outside the 4 x 6 grid")
        );
        assert_eq!(
            page_problem([Item::numpad().size(3, 3), Item::text("Home").at(2, 2)]),
            page("item 2 at (2, 2) overlaps item 1")
        );

        let grid = Page::new("main", "Main").grid(9, 6);
        let entity = remote().with_user_interface(UserInterface::new().page(grid));
        let problem = page("the grid is 9 x 6, not between 1 x 1 and 8 x 12");
        assert_eq!(checked(&entity), Err(problem));
    }

    #[test]
    fn items_are_checked_for_what_they_show_and_send() {
        let page =
            |problem: &str| format!("user interface: page `main`: item 1 at (0, 0): {problem}");
        assert_eq!(
            page_problem([Item::text("")]),
            page("a text item has no text")
        );
        assert_eq!(
            page_problem([Item::icon("play")]),
            page("the icon `play` is neither `uc:<name>` nor `custom:<name>`")
        );
        assert_eq!(
            page_problem([Item::numpad().command("HOME")]),
            page("only text and icon items send a command")
        );
        assert_eq!(
            page_problem([Item::text("Guide").command("GUIDE")]),
            page(
                "`GUIDE` is not a simple command of the entity; add it to the simple commands or \
                 send it with `send_cmd`"
            )
        );

        let switch = Page::new("main", "Main").item(Item::toggle(Toggle::new()));
        let entity = Remote::entity("remote-1", "Remote")
            .with_user_interface(UserInterface::new().page(switch));
        let problem = page("a power switch needs the feature `on_off`");
        assert_eq!(checked(&entity), Err(problem));
    }

    #[test]
    fn pages_and_backgrounds_are_checked() {
        let ui = |ui: UserInterface| checked(&remote().with_user_interface(ui)).unwrap_err();
        let main = || Page::new("main", "Main");
        assert_eq!(
            ui(UserInterface::new().page(main()).page(main())),
            "user interface: page `main` exists twice"
        );
        assert_eq!(
            ui(UserInterface::new()
                .page(main())
                .page(Page::new("", "More"))),
            "user interface: page 2 has no id"
        );
        assert_eq!(
            ui(UserInterface::new().page(main().background(Background::new("room.jpg")))),
            "user interface: page `main`: the background image `room.jpg` is not `custom:<name>`"
        );
        assert_eq!(
            ui(UserInterface::new().background(Background::new("custom:room.jpg").dim(90))),
            "user interface: the background is dimmed by 90 percent, more than 80"
        );
    }

    #[test]
    fn options_that_are_not_in_the_format_of_the_api_are_refused() {
        let mut entity = remote();
        entity
            .def
            .options
            .insert("button_mapping".into(), json!([{ "button": "TURBO" }]));
        let problem = checked(&entity).unwrap_err();
        assert!(
            problem.starts_with("button_mapping: unknown variant `TURBO`"),
            "{problem}"
        );
    }
}
