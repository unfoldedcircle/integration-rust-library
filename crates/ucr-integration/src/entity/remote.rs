//! The remote entity.

use std::str::FromStr;
use std::time::Duration;

use serde_json::{Map, Value};
use uc_api::intg::{IntgRemoteCommand, IntgRemoteFeature, IntgRemoteOptionField};

use super::params::Params;
use super::ui::{self, ButtonMapping, UserInterface};
use super::{CommandError, Entity, EntityKind, STATE, UNAVAILABLE, UNKNOWN, sealed};
use crate::Text;

/// A device that is controlled with named commands, like the buttons of its remote control:
/// the commands of an IR device, or of a device whose functions do not fit a media player.
///
/// ```
/// use ucr_integration::entity::{Remote, RemoteFeature, RemoteState};
///
/// let projector = Remote::entity("remote.projector", "Projector")
///     .with_features([RemoteFeature::SendCmd, RemoteFeature::OnOff])
///     .with_simple_commands(["LENS_MEMORY_1", "LENS_MEMORY_2", "ECO_MODE"])
///     .with_attributes(RemoteState::Off);
/// ```
///
/// # Press and hold
///
/// A remote entity made with [`with_press_and_hold`](Entity::with_press_and_hold) gets a held
/// button as one [`RemoteCommand::Hold`] and one [`RemoteCommand::Release`], instead of a
/// stream of [`RemoteCommand::Send`]s with a repeat count. The library turns the requests of
/// the Remote into these two:
///
/// - A tap is a [`Send`](RemoteCommand::Send). A held button is sent again and again with
///   `press: true`, from its first auto-repeat on, about 600 ms after the press. The first of
///   these is the [`Hold`](RemoteCommand::Hold); the library answers the others itself and does
///   not pass them on. A held button gets no `Send` before its `Hold`: the Remote sends the tap
///   at the release of a button that was not held. Until remote-ui#127 is fixed, the Remote
///   still sends a tap at the press of a physical button, before the hold.
/// - The hold ends when the user releases the button (`stop_send`), when no request followed
///   for 300 ms, when the Remote is gone or in standby, when another command arrives for an
///   entity of the same device, when the entity is removed, and when the driver stops. The
///   handler then gets the [`Release`](RemoteCommand::Release) with the
///   [reason](ReleaseReason).
///
/// For the driver:
///
/// - Every `Hold` the handler was called with is followed by exactly one `Release` of the same
///   command, before any other command of the device, also when the `Hold` failed. A `Hold`
///   that never reached the handler, because the hold ended while it waited behind other
///   commands, gets none: the device was never told to hold the key.
/// - Start the long press in `Hold` and return: the `Release` waits for the handler to
///   return, up to the command timeout.
/// - A `stop_send` while nothing is held is a [`Stop`](RemoteCommand::Stop): end what the
///   driver still runs for the entity, such as the repeats of a `Send` it answered early, and
///   answer `Ok`, also when nothing runs.
///
/// The press-and-hold messages of the Integration API are documented as a draft; the Remote
/// sends them to entities with the feature `stop_send`.
#[derive(Debug, Clone, Copy)]
pub struct Remote;

impl Remote {
    /// Defines a remote entity with the feature [`RemoteFeature::SendCmd`].
    ///
    /// `id` identifies the entity in the driver and must not change, because the Remote stores
    /// it for every entity the user configured.
    pub fn entity(id: impl Into<String>, name: impl Into<Text>) -> Entity<Remote> {
        Entity::<Remote>::new(uc_api::EntityType::Remote.as_ref(), id, name)
            .with_features([RemoteFeature::SendCmd])
    }
}

impl Entity<Remote> {
    /// Sets the features of the entity, replacing the ones set before.
    #[must_use]
    pub fn with_features(mut self, features: impl IntoIterator<Item = RemoteFeature>) -> Self {
        let name = |feature| {
            let feature = match feature {
                RemoteFeature::SendCmd => IntgRemoteFeature::SendCmd,
                RemoteFeature::OnOff => IntgRemoteFeature::OnOff,
                RemoteFeature::Toggle => IntgRemoteFeature::Toggle,
                RemoteFeature::PressAndHold => IntgRemoteFeature::StopSend,
            };
            feature.as_ref().to_owned()
        };
        self.def.features = features.into_iter().map(name).collect();
        self
    }

    /// Adds the feature [`RemoteFeature::PressAndHold`]: a held button arrives as one
    /// [`RemoteCommand::Hold`] and one [`RemoteCommand::Release`], see the
    /// [`Remote`](Remote#press-and-hold). Call it after
    /// [`with_features`](Self::with_features), which replaces the features.
    #[must_use]
    pub fn with_press_and_hold(mut self) -> Self {
        let feature = IntgRemoteFeature::StopSend.as_ref();
        if !self.def.features.iter().any(|f| f == feature) {
            self.def.features.push(feature.to_owned());
        }
        self
    }

    /// Sets the names of the commands the device takes. The user can put them on buttons; the
    /// handler receives them in [`RemoteCommand::Send`]. A name has no whitespace and is not the
    /// name of a command of the entity itself, like `on`. The Integration API states up to 20
    /// characters; a longer name, up to 60, is taken with a warning.
    #[must_use]
    pub fn with_simple_commands<S: Into<String>>(
        self,
        commands: impl IntoIterator<Item = S>,
    ) -> Self {
        let commands: Vec<String> = commands.into_iter().map(Into::into).collect();
        self.option(IntgRemoteOptionField::SimpleCommands, commands)
    }

    /// Sets which commands the physical buttons of the Remote send, see
    /// [`entity::ui`](super::ui). Without a mapping the Remote maps the simple commands whose
    /// names it knows.
    #[must_use]
    pub fn with_button_mapping(self, mapping: impl IntoIterator<Item = ButtonMapping>) -> Self {
        let mapping: Vec<Value> = mapping.into_iter().map(json).collect();
        self.option(IntgRemoteOptionField::ButtonMapping, mapping)
    }

    /// Sets the pages of on-screen buttons for the commands, see [`entity::ui`](super::ui).
    /// Without pages the Remote makes some from the simple commands whose names it knows.
    #[must_use]
    pub fn with_user_interface(self, user_interface: UserInterface) -> Self {
        self.option(IntgRemoteOptionField::UserInterface, json(user_interface))
    }

    fn option(mut self, option: IntgRemoteOptionField, value: impl Into<Value>) -> Self {
        self.def
            .options
            .insert(option.as_ref().to_owned(), value.into());
        self
    }
}

/// The JSON of a button mapping or a user interface.
fn json(value: impl serde::Serialize) -> Value {
    // They are maps with text keys, texts and numbers: serializing cannot fail.
    serde_json::to_value(value).unwrap_or_default()
}

/// What a remote entity can do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum RemoteFeature {
    /// It sends commands. Every remote entity has this feature.
    SendCmd,
    /// The device has commands to turn it on and off.
    OnOff,
    /// The device has a command that toggles its power.
    Toggle,
    /// A held button arrives as one [`RemoteCommand::Hold`] and one [`RemoteCommand::Release`],
    /// see [`with_press_and_hold`](Entity::with_press_and_hold). Its name in the Integration API
    /// is `stop_send`.
    PressAndHold,
}

/// Why a hold ended, in [`RemoteCommand::Release`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ReleaseReason {
    /// The user released the button (`stop_send`).
    Released,
    /// No request of the held button came for the keep-alive limit, 300 ms: the release got
    /// lost, or the Remote stopped sending.
    KeepAliveTimeout,
    /// The Remote that holds the button disconnected, asked to disconnect, or went to standby.
    RemoteGone,
    /// Another command arrived for an entity of the same device, or for this entity if it has
    /// no device.
    Replaced,
    /// The entity was removed.
    Removed,
    /// The driver stops.
    Shutdown,
}

/// The state of the device a remote entity controls.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum RemoteState {
    /// The device is on.
    On,
    /// The device is off.
    Off,
    /// The device cannot be reached. The Remote shows the entity as inactive.
    Unavailable,
    /// The state of the device is not known, as for most IR devices.
    Unknown,
}

/// A change of the attributes of a remote entity. It has one attribute, its state, so a
/// [`RemoteState`] can be used wherever an update is expected.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RemoteUpdate {
    state: Option<RemoteState>,
}

impl RemoteUpdate {
    /// An update that changes nothing yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the state.
    #[must_use]
    pub fn state(mut self, state: RemoteState) -> Self {
        self.state = Some(state);
        self
    }
}

impl From<RemoteState> for RemoteUpdate {
    fn from(state: RemoteState) -> Self {
        Self::new().state(state)
    }
}

/// A command for a remote entity.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum RemoteCommand {
    /// Turn the device on.
    On,
    /// Turn the device off.
    Off,
    /// Toggle the power of the device.
    Toggle,
    /// Send one command.
    #[non_exhaustive]
    Send {
        /// The name of the command.
        command: String,
        /// How many times to send it; 1 for once. A Remote that sends 0 means once, too.
        repeat: u32,
        /// The pause between the repetitions. `None` if the Remote did not say: the driver
        /// picks a delay that suits the command and the device.
        delay: Option<Duration>,
        /// How long to hold the command before it is released, for a long press.
        hold: Duration,
    },
    /// Send several commands, one after the other.
    #[non_exhaustive]
    SendSequence {
        /// The names of the commands, in order.
        sequence: Vec<String>,
        /// How many times to send the whole sequence; 1 for once. A Remote that sends 0 means
        /// once, too. The sequence is repeated, not each command: `[A, B]` with `repeat: 2` is
        /// `A B A B`, not `A A B B`.
        repeat: u32,
        /// The pause between the commands. `None` if the Remote did not say: the driver picks a
        /// delay that suits the commands and the device.
        delay: Option<Duration>,
        /// How long to hold each command before it is released.
        hold: Duration,
    },
    /// A button is held: start the long press of the command. Only for an entity with
    /// [`RemoteFeature::PressAndHold`], once per hold; a [`Release`](Self::Release) follows.
    /// Start the long press and return.
    #[non_exhaustive]
    Hold {
        /// The name of the command.
        command: String,
    },
    /// The held button is released, or the hold ended otherwise: end the long press of the
    /// command. Exactly once after every [`Hold`](Self::Hold) the handler was called with, also
    /// when it failed. The result is only logged.
    #[non_exhaustive]
    Release {
        /// The name of the command, as in the `Hold`.
        command: String,
        /// Why the hold ended.
        reason: ReleaseReason,
    },
    /// The Remote asks to stop sending (`stop_send`) while nothing is held: end what the
    /// driver still runs for the entity, such as the repeats of a [`Send`](Self::Send) it
    /// answered early. Answer `Ok` also when nothing runs. Only for an entity with
    /// [`RemoteFeature::PressAndHold`].
    #[non_exhaustive]
    Stop {
        /// The command to stop. `None` for all: the Remote sends no command today.
        command: Option<String>,
    },
}

impl RemoteCommand {
    /// The command id of the Integration API, as a Remote sends it, such as `send_cmd`: for log
    /// lines and error texts, also of a command the driver does not support. The name stays
    /// valid after the command is taken apart.
    pub fn name(&self) -> &'static str {
        match self {
            Self::On => IntgRemoteCommand::On.as_ref(),
            Self::Off => IntgRemoteCommand::Off.as_ref(),
            Self::Toggle => IntgRemoteCommand::Toggle.as_ref(),
            Self::Send { .. } => IntgRemoteCommand::SendCmd.as_ref(),
            Self::SendSequence { .. } => IntgRemoteCommand::SendCmdSequence.as_ref(),
            Self::Hold { .. } => IntgRemoteCommand::SendCmd.as_ref(),
            Self::Release { .. } | Self::Stop { .. } => IntgRemoteCommand::StopSend.as_ref(),
        }
    }
}

/// The largest repeat count, delay and hold time in milliseconds of the remote entity
/// documentation: the values a Remote stores and sends. The commands of buttons and pages must
/// keep to them; a larger value in a command of a Remote is taken as the largest.
pub(super) const MAX_REPEAT: i64 = 100;
pub(super) const MAX_MILLIS: i64 = 10_000;

impl sealed::Sealed for Remote {}

impl EntityKind for Remote {
    type Command = RemoteCommand;
    type Update = RemoteUpdate;

    fn parse_command(
        cmd_id: &str,
        params: Map<String, Value>,
    ) -> Result<Self::Command, CommandError> {
        let params = Params::new(params);
        let millis = |name| -> Result<Option<Duration>, CommandError> {
            let millis = params.at_most(name, MAX_MILLIS)?;
            Ok(millis.map(|millis| Duration::from_millis(millis.unsigned_abs())))
        };
        // The API leaves the hold time at 0 and the delay to the driver when they are missing.
        let hold = || millis("hold").map(Option::unwrap_or_default);
        // 0 is what a Remote's editor allows besides 1 for "once".
        let repeat = || {
            let repeat = params.at_most("repeat", MAX_REPEAT)?.unwrap_or(1).max(1);
            Ok::<_, CommandError>(u32::try_from(repeat).unwrap_or(1))
        };
        match IntgRemoteCommand::from_str(cmd_id) {
            Ok(IntgRemoteCommand::On) => Ok(RemoteCommand::On),
            Ok(IntgRemoteCommand::Off) => Ok(RemoteCommand::Off),
            Ok(IntgRemoteCommand::Toggle) => Ok(RemoteCommand::Toggle),
            Ok(IntgRemoteCommand::SendCmd) => Ok(RemoteCommand::Send {
                command: params.required_text("command")?.to_owned(),
                repeat: repeat()?,
                delay: millis("delay")?,
                hold: hold()?,
            }),
            Ok(IntgRemoteCommand::SendCmdSequence) => {
                let missing = || CommandError::BadRequest("missing parameter: sequence".into());
                let sequence = params.texts("sequence")?.filter(|s| !s.is_empty());
                Ok(RemoteCommand::SendSequence {
                    sequence: sequence.ok_or_else(missing)?,
                    repeat: repeat()?,
                    delay: millis("delay")?,
                    hold: hold()?,
                })
            }
            // The engine passes it only for an entity with press-and-hold and nothing held.
            Ok(IntgRemoteCommand::StopSend) => Ok(RemoteCommand::Stop {
                command: params.text("command")?.map(str::to_owned),
            }),
            Err(_) => Err(CommandError::unknown_command(cmd_id)),
        }
    }

    fn held(command: String, release: Option<ReleaseReason>) -> Option<Self::Command> {
        Some(match release {
            None => RemoteCommand::Hold { command },
            Some(reason) => RemoteCommand::Release { command, reason },
        })
    }

    fn validate(features: &[String], options: &Map<String, Value>) -> Result<(), String> {
        ui::check(features, options)
    }

    fn attributes(update: Self::Update) -> Map<String, Value> {
        let mut attributes = Map::new();
        if let Some(state) = update.state {
            let state = match state {
                RemoteState::On => "ON",
                RemoteState::Off => "OFF",
                RemoteState::Unavailable => UNAVAILABLE,
                RemoteState::Unknown => UNKNOWN,
            };
            attributes.insert(STATE.to_owned(), state.into());
        }
        attributes
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::entity::params::tests::map;
    use crate::entity::ui::{Page, PhysicalButton};

    #[test]
    fn definition() {
        let entity = Remote::entity("remote-1", "Remote");
        assert_eq!(
            serde_json::to_value(&entity.def).unwrap(),
            json!({
                "entity_id": "remote-1",
                "entity_type": "remote",
                "name": { "en": "Remote" },
                "features": ["send_cmd"]
            })
        );
        let mapping = json!([{ "button": "HOME", "short_press": { "cmd_id": "HOME" } }]);
        let pages = json!({ "pages": [{
            "page_id": "main",
            "name": "Main",
            "grid": { "width": 4, "height": 6 },
            "items": []
        }] });
        let entity = Remote::entity("remote-1", "Remote")
            .with_features([
                RemoteFeature::SendCmd,
                RemoteFeature::OnOff,
                RemoteFeature::Toggle,
            ])
            .with_simple_commands(["HOME", "ECO_MODE"])
            .with_button_mapping([ButtonMapping::new(PhysicalButton::Home).short_press("HOME")])
            .with_user_interface(UserInterface::new().page(Page::new("main", "Main")));
        let def = serde_json::to_value(&entity.def).unwrap();
        assert_eq!(def["features"], json!(["send_cmd", "on_off", "toggle"]));
        assert_eq!(
            def["options"],
            json!({
                "simple_commands": ["HOME", "ECO_MODE"],
                "button_mapping": mapping,
                "user_interface": pages
            })
        );
    }

    #[test]
    fn updates() {
        let attributes = |update: RemoteUpdate| Value::Object(Remote::attributes(update));
        assert_eq!(attributes(RemoteUpdate::new()), json!({}));
        for (state, name) in [
            (RemoteState::On, "ON"),
            (RemoteState::Off, "OFF"),
            (RemoteState::Unavailable, "UNAVAILABLE"),
            (RemoteState::Unknown, "UNKNOWN"),
        ] {
            assert_eq!(attributes(state.into()), json!({ "state": name }));
        }
    }

    #[test]
    fn commands() {
        let parse = |cmd_id, params: Value| Remote::parse_command(cmd_id, map(params));
        let none = Duration::ZERO;
        assert_eq!(parse("on", json!({})), Ok(RemoteCommand::On));
        assert_eq!(parse("off", json!({})), Ok(RemoteCommand::Off));
        assert_eq!(parse("toggle", json!({})), Ok(RemoteCommand::Toggle));
        assert_eq!(
            parse("send_cmd", json!({ "command": "HOME" })),
            Ok(RemoteCommand::Send {
                command: "HOME".into(),
                repeat: 1,
                delay: None,
                hold: none
            })
        );
        // 0 means once; a missing delay is the driver's choice.
        assert_eq!(
            parse("send_cmd", json!({ "command": "HOME", "repeat": 0 })),
            Ok(RemoteCommand::Send {
                command: "HOME".into(),
                repeat: 1,
                delay: None,
                hold: none
            })
        );
        assert_eq!(
            parse(
                "send_cmd",
                json!({ "command": "VOLUME_UP", "repeat": 3, "delay": 100, "hold": 500 })
            ),
            Ok(RemoteCommand::Send {
                command: "VOLUME_UP".into(),
                repeat: 3,
                delay: Some(Duration::from_millis(100)),
                hold: Duration::from_millis(500)
            })
        );
        assert_eq!(
            parse(
                "send_cmd_sequence",
                json!({ "sequence": ["1", "2", "ENTER"], "delay": 200 })
            ),
            Ok(RemoteCommand::SendSequence {
                sequence: vec!["1".into(), "2".into(), "ENTER".into()],
                repeat: 1,
                delay: Some(Duration::from_millis(200)),
                hold: none
            })
        );
        // Over the limits of the documentation: the command runs with the largest values.
        assert_eq!(
            parse(
                "send_cmd",
                json!({ "command": "HOME", "repeat": 500, "delay": 20000, "hold": 20000 })
            ),
            Ok(RemoteCommand::Send {
                command: "HOME".into(),
                repeat: 100,
                delay: Some(Duration::from_secs(10)),
                hold: Duration::from_secs(10)
            })
        );
        // However large: beyond `i64`, or written as a float.
        assert_eq!(
            parse(
                "send_cmd",
                json!({ "command": "HOME", "repeat": u64::MAX, "delay": 1e15, "hold": 1e300 })
            ),
            Ok(RemoteCommand::Send {
                command: "HOME".into(),
                repeat: 100,
                delay: Some(Duration::from_secs(10)),
                hold: Duration::from_secs(10)
            })
        );
        for (cmd_id, params, error) in [
            ("send_cmd", json!({}), "missing parameter: command"),
            (
                "send_cmd",
                json!({ "command": "HOME", "delay": -1 }),
                "invalid parameter: delay",
            ),
            (
                "send_cmd",
                json!({ "command": "HOME", "hold": "long" }),
                "invalid parameter: hold",
            ),
            (
                "send_cmd_sequence",
                json!({}),
                "missing parameter: sequence",
            ),
            (
                "send_cmd_sequence",
                json!({ "sequence": [] }),
                "missing parameter: sequence",
            ),
            (
                "send_cmd_sequence",
                json!({ "sequence": "HOME" }),
                "invalid parameter: sequence",
            ),
        ] {
            assert_eq!(
                parse(cmd_id, params),
                Err(CommandError::BadRequest(error.into())),
                "{cmd_id}"
            );
        }
        assert!(matches!(
            parse("learn", json!({})),
            Err(CommandError::NotImplemented(_))
        ));
        // `stop_send` with and without the command, as the Remote sends it today.
        assert_eq!(
            parse("stop_send", json!({})),
            Ok(RemoteCommand::Stop { command: None })
        );
        assert_eq!(
            parse("stop_send", json!({ "command": "VOLUME_UP" })),
            Ok(RemoteCommand::Stop {
                command: Some("VOLUME_UP".into())
            })
        );
    }
}
