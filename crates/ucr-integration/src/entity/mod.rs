//! Entities: what a driver offers to the Remote.

mod button;
mod climate;
mod cover;
mod handle;
mod ir_emitter;
mod light;
mod media_player;
mod number;
mod params;
mod raw;
mod remote;
mod rules;
mod select;
mod sensor;
mod switch;
pub mod ui;
mod voice_assistant;
mod webview;
pub(crate) mod worker;

use std::marker::PhantomData;

use serde_json::{Map, Value};

pub use self::button::{Button, ButtonCommand, ButtonState, ButtonUpdate};
pub use self::climate::{
    Climate, ClimateCommand, ClimateFeature, ClimateUpdate, HvacMode, TemperatureUnit,
};
pub use self::cover::{
    Cover, CoverCommand, CoverDeviceClass, CoverFeature, CoverState, CoverUpdate,
};
#[cfg(any(test, feature = "testing"))]
pub use self::handle::ReportedUpdates;
pub use self::handle::{CommandHandler, EntityHandle};
pub(crate) use self::handle::{add, add_media_player, add_voice_assistant};
pub use self::ir_emitter::{IrEmitter, IrEmitterCommand, IrEmitterState, IrEmitterUpdate};
pub use self::light::{Light, LightCommand, LightFeature, LightState, LightUpdate};
pub use self::media_player::{
    GroupMember, MediaPlayer, MediaPlayerCommand, MediaPlayerDeviceClass, MediaPlayerFeature,
    MediaPlayerState, MediaPlayerUpdate, PlayAction, RepeatMode, StableIds,
};
pub use self::number::{
    Number, NumberCommand, NumberDeviceClass, NumberDisplayMode, NumberFeature, NumberState,
    NumberUpdate,
};
pub use self::raw::{Raw, RawCommand, RawUpdate};
pub use self::remote::{Remote, RemoteCommand, RemoteFeature, RemoteState, RemoteUpdate};
pub use self::select::{Select, SelectCommand, SelectState, SelectUpdate};
pub use self::sensor::{Sensor, SensorDeviceClass, SensorState, SensorUpdate, SensorValue};
pub use self::switch::{
    Switch, SwitchCommand, SwitchDeviceClass, SwitchFeature, SwitchState, SwitchUpdate,
};
pub use self::voice_assistant::{
    VoiceAssistant, VoiceAssistantFeature, VoiceAssistantState, VoiceAssistantUpdate,
};
pub use self::webview::{
    Webview, WebviewAuth, WebviewButtonAction, WebviewCookie, WebviewFunction, WebviewKey,
    WebviewState, WebviewUpdate, WebviewUserAgent,
};
use crate::Text;
use crate::protocol::entity::EntityDef;

/// The states every entity can have besides the ones of its kind.
pub(crate) const UNAVAILABLE: &str = "UNAVAILABLE";
pub(crate) const UNKNOWN: &str = "UNKNOWN";
/// The attribute that holds the state of an entity.
pub(crate) const STATE: &str = "state";

mod sealed {
    pub trait Sealed {}
}

/// A kind of entity, such as [`Switch`] or [`Button`].
///
/// The kind decides which commands an entity receives and which attributes it has. It is the
/// type parameter of [`Entity`], [`EntityHandle`] and [`CommandHandler`].
///
/// The trait cannot be implemented outside the library. For an entity type without a kind, use
/// [`Raw`].
pub trait EntityKind: sealed::Sealed + Send + Sync + 'static {
    /// A command for an entity of the kind.
    type Command: Send + 'static;
    /// A change of attributes of an entity of the kind.
    type Update: Send + 'static;

    #[doc(hidden)]
    fn parse_command(
        cmd_id: &str,
        params: Map<String, Value>,
    ) -> Result<Self::Command, CommandError>;

    #[doc(hidden)]
    fn attributes(update: Self::Update) -> Map<String, Value>;

    /// Checks what the kind can check of a definition. The error names the problem.
    #[doc(hidden)]
    fn validate(_features: &[String], _options: &Map<String, Value>) -> Result<(), String> {
        Ok(())
    }
}

/// The command handler of an entity that has no commands, such as a [`Sensor`].
///
/// ```no_run
/// use ucr_integration::entity::{NoCommands, Sensor, SensorDeviceClass};
///
/// # async fn example(handle: ucr_integration::IntegrationHandle) -> Result<(), ucr_integration::Error> {
/// let outside = Sensor::entity("sensor.outside", "Outside")
///     .with_device_class(SensorDeviceClass::Temperature);
/// let outside = handle.add_entity(outside, NoCommands).await?;
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, Copy, Default)]
pub struct NoCommands;

impl<K> CommandHandler<K> for NoCommands
where
    K: EntityKind<Command = std::convert::Infallible>,
{
    async fn command(
        &self,
        _entity: &EntityHandle<K>,
        command: std::convert::Infallible,
    ) -> Result<(), CommandError> {
        // There is no such command, so this is never called.
        match command {}
    }
}

/// The definition of an entity: what a Remote needs to know to offer it to the user.
///
/// Created by the `entity` function of a kind, for example [`Switch::entity`], and given to
/// [`IntegrationHandle::add_entity`](crate::IntegrationHandle::add_entity).
///
/// ```
/// use ucr_integration::entity::{Switch, SwitchFeature, SwitchState};
///
/// let lamp = Switch::entity("switch.desk", "Desk lamp")
///     .with_features([SwitchFeature::OnOff, SwitchFeature::Toggle])
///     .with_area("Office")
///     .with_attributes(SwitchState::Off);
/// assert_eq!(lamp.id(), "switch.desk");
/// ```
#[derive(Debug, Clone)]
pub struct Entity<K: EntityKind> {
    pub(crate) def: EntityDef,
    /// The attributes the entity has when it is added.
    pub(crate) attributes: Map<String, Value>,
    kind: PhantomData<fn() -> K>,
}

impl<K: EntityKind> Entity<K> {
    pub(crate) fn new(entity_type: &str, id: impl Into<String>, name: impl Into<Text>) -> Self {
        Self {
            def: EntityDef {
                entity_id: id.into(),
                entity_type: entity_type.to_owned(),
                device_class: None,
                name: name.into(),
                icon: None,
                description: None,
                features: Vec::new(),
                area: None,
                options: Map::new(),
            },
            attributes: Map::new(),
            kind: PhantomData,
        }
    }

    /// The id of the entity.
    pub fn id(&self) -> &str {
        &self.def.entity_id
    }

    /// The definition as a Remote receives it in `available_entities`: the id, the type, the
    /// name, the features, the options and the other fields that are set, without the
    /// attributes. For the tests of a driver that builds its entities.
    ///
    /// ```
    /// use ucr_integration::entity::{Switch, SwitchFeature};
    ///
    /// let lamp = Switch::entity("switch.desk", "Desk lamp").with_features([SwitchFeature::Toggle]);
    /// let definition = lamp.definition();
    /// assert_eq!(definition["entity_type"], "switch");
    /// assert_eq!(definition["features"], serde_json::json!(["toggle"]));
    /// ```
    pub fn definition(&self) -> Value {
        serde_json::to_value(&self.def).expect("a definition serializes to JSON")
    }

    /// Sets the icon, for example `uc:light`. Without one the Remote uses the icon of the
    /// entity type.
    #[must_use]
    pub fn with_icon(mut self, icon: impl Into<String>) -> Self {
        self.def.icon = Some(icon.into());
        self
    }

    /// Sets a description for the user.
    #[must_use]
    pub fn with_description(mut self, description: impl Into<Text>) -> Self {
        self.def.description = Some(description.into());
        self
    }

    /// Sets the area the entity is in, for example `Living room`.
    #[must_use]
    pub fn with_area(mut self, area: impl Into<String>) -> Self {
        self.def.area = Some(area.into());
        self
    }

    /// Sets attributes the entity has from the start. Without them the entity has no state
    /// until its first [`update`](EntityHandle::update).
    #[must_use]
    pub fn with_attributes(mut self, attributes: impl Into<K::Update>) -> Self {
        self.attributes.extend(K::attributes(attributes.into()));
        self
    }
}

/// Why a command was not executed. The Remote shows the user that the command failed.
///
/// A [`CommandHandler`] returns it; the library sends it to the Remote as the status code in the
/// parentheses, with the text.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum CommandError {
    /// The command or one of its parameters is not valid (400).
    #[error("bad request: {0}")]
    BadRequest(String),
    /// What the command refers to does not exist (404).
    #[error("not found: {0}")]
    NotFound(String),
    /// The device did not answer in time (408). Also sent by the library when a handler does
    /// not finish within the command timeout.
    #[error("timeout")]
    Timeout,
    /// The command conflicts with one that is running (409), such as an IR emitter asked to
    /// send another code while it sends one.
    #[error("conflict: {0}")]
    Conflict(String),
    /// The entity does not support the command (501).
    #[error("not implemented: {0}")]
    NotImplemented(String),
    /// The device cannot be reached at the moment (503).
    #[error("service unavailable: {0}")]
    ServiceUnavailable(String),
    /// The command failed for another reason (500).
    #[error("{0}")]
    Failed(String),
}

impl CommandError {
    /// The status code of the response the Remote gets, such as 503 for
    /// [`ServiceUnavailable`](Self::ServiceUnavailable).
    pub fn status(&self) -> u16 {
        match self {
            Self::BadRequest(_) => 400,
            Self::NotFound(_) => 404,
            Self::Timeout => 408,
            Self::Conflict(_) => 409,
            Self::NotImplemented(_) => 501,
            Self::ServiceUnavailable(_) => 503,
            Self::Failed(_) => 500,
        }
    }

    /// The error code of the response.
    pub(crate) fn code(&self) -> &'static str {
        match self {
            Self::BadRequest(_) => "BAD_REQUEST",
            Self::NotFound(_) => "NOT_FOUND",
            Self::Timeout => "TIMEOUT",
            Self::Conflict(_) => "CONFLICT",
            Self::NotImplemented(_) => "NOT_IMPLEMENTED",
            Self::ServiceUnavailable(_) => "SERVICE_UNAVAILABLE",
            Self::Failed(_) => "INTERNAL_ERROR",
        }
    }

    /// The error for a command id a kind does not know.
    pub(crate) fn unknown_command(cmd_id: &str) -> Self {
        Self::NotImplemented(format!("unknown command: {cmd_id}"))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// The name of each command is the command id it was read from.
    #[test]
    fn the_name_of_a_command_is_its_command_id() {
        // The parameters of every command of a kind, so each one can be read.
        let media = json!({
            "media_position": 90, "volume": 50, "repeat": "ALL", "shuffle": true,
            "source": "HDMI 1", "mode": "Movie", "media_id": "album-7",
            "group_members": ["media_player.kitchen"]
        });
        let others = json!({
            "position": 40, "hvac_mode": "HEAT", "temperature": 21, "option": "Red", "value": 3,
            "code": "0000 006D", "command": "HOME", "sequence": ["UP", "DOWN"]
        });
        macro_rules! names {
            ($kind:ty, $params:ident: $($name:literal),+ $(,)?) => {
                for name in [$($name),+] {
                    let params = params::tests::map($params.clone());
                    let command = <$kind as EntityKind>::parse_command(name, params)
                        .unwrap_or_else(|error| panic!("{name}: {error}"));
                    assert_eq!(command.name(), name);
                }
            };
        }
        names!(Button, others: "push");
        names!(Switch, others: "on", "off", "toggle");
        names!(Light, others: "on", "off", "toggle");
        names!(Cover, others: "open", "close", "stop", "position");
        names!(Climate, others: "on", "off", "hvac_mode", "target_temperature");
        names!(Select, others: "select_option", "select_first", "select_last", "select_next", "select_previous");
        names!(Number, others: "set_value", "increment", "decrement");
        names!(IrEmitter, others: "send_ir", "stop_ir");
        names!(Remote, others: "on", "off", "toggle", "send_cmd", "send_cmd_sequence");
        names!(MediaPlayer, media:
            "on", "off", "toggle", "play_pause", "stop", "previous", "next", "fast_forward",
            "rewind", "seek", "volume", "volume_up", "volume_down", "mute_toggle", "mute",
            "unmute", "repeat", "shuffle", "channel_up", "channel_down", "cursor_up",
            "cursor_down", "cursor_left", "cursor_right", "cursor_enter", "digit_0", "digit_1",
            "digit_2", "digit_3", "digit_4", "digit_5", "digit_6", "digit_7", "digit_8",
            "digit_9", "function_red", "function_green", "function_yellow", "function_blue",
            "home", "menu", "context_menu", "guide", "info", "back", "select_source",
            "select_sound_mode", "record", "my_recordings", "live", "eject", "open_close",
            "audio_track", "subtitle", "settings", "play_media", "clear_playlist", "join", "unjoin",
            "set_group", "group_volume", "group_volume_up", "group_volume_down",
            "group_mute_toggle", "group_mute", "group_unmute",
            // A simple command.
            "SLEEP",
        );
        // `unjoin` without members; with them it is `UnjoinMembers`, read above.
        assert_eq!(MediaPlayerCommand::Unjoin.name(), "unjoin");
    }

    /// The name stays valid after the command is taken apart, as for a log line once the
    /// device has answered.
    #[test]
    fn the_name_of_a_command_outlives_it() {
        let command = RemoteCommand::Toggle;
        let name = command.name();
        drop(command);
        assert_eq!(name, "toggle");

        let names = [
            MediaPlayerCommand::PlayPause,
            MediaPlayerCommand::Simple("SLEEP".into()),
        ]
        .map(|command| {
            let name = command.name();
            drop(command);
            name
        });
        assert_eq!(names, ["play_pause", "SLEEP"]);
    }

    /// The commands read `null` as "not set" and refuse a value of another JSON type with 400,
    /// before the handler runs.
    #[test]
    fn commands_read_null_as_not_set_and_refuse_other_types() {
        let params = |value: Value| params::tests::map(value);
        let bad =
            |result: Result<(), CommandError>| result.expect_err("a bad request").status() == 400;

        // An optional flag: `null` takes the default.
        let next = Select::parse_command("select_next", params(json!({ "cycle": null })));
        assert_eq!(next, Ok(SelectCommand::Next { cycle: true }));
        for value in [json!([true]), json!({ "a": true }), json!("true"), json!(1)] {
            let next = Select::parse_command("select_next", params(json!({ "cycle": value })));
            assert!(bad(next.map(drop)), "{value}");
        }

        // A required text, integer and list of texts: `null` is missing.
        for value in [
            json!(null),
            json!(["HDMI 1"]),
            json!({ "a": "HDMI 1" }),
            json!(1),
        ] {
            let result = Select::parse_command("select_option", params(json!({ "option": value })));
            assert!(bad(result.map(drop)), "{value}");
        }
        for (cmd_id, name) in [("seek", "media_position"), ("volume", "volume")] {
            for value in [json!(null), json!([1]), json!({ "a": 1 }), json!("1")] {
                let result = MediaPlayer::parse_command(cmd_id, params(json!({ name: value })));
                assert!(bad(result.map(drop)), "{cmd_id} {value}");
            }
        }
        for value in [
            json!(null),
            json!("HOME"),
            json!({ "a": "HOME" }),
            json!([1]),
        ] {
            let params = params(json!({ "sequence": value }));
            let result = Remote::parse_command("send_cmd_sequence", params);
            assert!(bad(result.map(drop)), "{value}");
        }
    }

    #[test]
    fn common_fields_of_a_definition() {
        let entity = Raw::entity(
            "sensor",
            "sensor.temp",
            Text::en("Temperature").with("de", "Temperatur"),
        )
        .with_icon("uc:temperature")
        .with_description("Outside")
        .with_area("Garden")
        .with_attributes(RawUpdate::new().set("state", "ON").set("value", 21.5));

        assert_eq!(entity.id(), "sensor.temp");
        assert_eq!(
            serde_json::to_value(&entity.def).unwrap(),
            json!({
                "entity_id": "sensor.temp",
                "entity_type": "sensor",
                "name": { "en": "Temperature", "de": "Temperatur" },
                "icon": "uc:temperature",
                "description": { "en": "Outside" },
                "features": [],
                "area": "Garden"
            })
        );
        assert_eq!(
            Value::Object(entity.attributes),
            json!({ "state": "ON", "value": 21.5 })
        );
    }

    #[test]
    fn command_errors_map_to_status_codes() {
        let errors = [
            (
                CommandError::BadRequest("x".into()),
                400,
                "BAD_REQUEST",
                "bad request: x",
            ),
            (
                CommandError::NotFound("x".into()),
                404,
                "NOT_FOUND",
                "not found: x",
            ),
            (CommandError::Timeout, 408, "TIMEOUT", "timeout"),
            (
                CommandError::NotImplemented("x".into()),
                501,
                "NOT_IMPLEMENTED",
                "not implemented: x",
            ),
            (
                CommandError::ServiceUnavailable("x".into()),
                503,
                "SERVICE_UNAVAILABLE",
                "service unavailable: x",
            ),
            (CommandError::Failed("x".into()), 500, "INTERNAL_ERROR", "x"),
        ];
        for (error, status, code, text) in errors {
            assert_eq!(error.status(), status);
            assert_eq!(error.code(), code);
            assert_eq!(error.to_string(), text);
        }
    }
}
