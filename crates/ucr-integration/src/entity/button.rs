//! The button entity.

use std::str::FromStr;

use serde_json::{Map, Value};

use super::{CommandError, Entity, EntityKind, STATE, UNAVAILABLE, UNKNOWN, sealed};
use crate::Text;

/// Something that starts an action which cannot be controlled further once started: running a
/// script, sending an IR code, restarting a device.
///
/// A button has no state besides being available. For something that is on or off, use
/// [`Switch`](super::Switch).
///
/// ```
/// use ucr_integration::entity::Button;
///
/// let restart = Button::entity("button.restart", "Restart").with_icon("uc:restart");
/// ```
#[derive(Debug, Clone, Copy)]
pub struct Button;

impl Button {
    /// Defines a button entity.
    ///
    /// `id` identifies the entity in the driver and must not change, because the Remote stores
    /// it for every entity the user configured.
    pub fn entity(id: impl Into<String>, name: impl Into<Text>) -> Entity<Button> {
        let mut entity = Entity::new(uc_api::EntityType::Button.as_ref(), id, name);
        let press = uc_api::ButtonFeature::Press.as_ref().to_owned();
        entity.def.features = vec![press];
        entity
    }
}

/// The state of a button.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ButtonState {
    /// The button can be pushed.
    Available,
    /// The button cannot be pushed at the moment. The Remote shows it as inactive.
    Unavailable,
    /// The driver does not know whether the button can be pushed.
    Unknown,
}

/// A change of the attributes of a button. A button has one attribute, its state, so a
/// [`ButtonState`] can be used wherever an update is expected.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ButtonUpdate {
    state: Option<ButtonState>,
}

impl ButtonUpdate {
    /// An update that changes nothing yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the state.
    #[must_use]
    pub fn state(mut self, state: ButtonState) -> Self {
        self.state = Some(state);
        self
    }
}

impl From<ButtonState> for ButtonUpdate {
    fn from(state: ButtonState) -> Self {
        Self::new().state(state)
    }
}

/// A command for a button.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ButtonCommand {
    /// The button was pushed.
    Push,
}

impl ButtonCommand {
    /// The command id of the Integration API, as a Remote sends it, such as `push`: for log
    /// lines and error texts, also of a command the driver does not support. The name stays
    /// valid after the command is taken apart.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Push => uc_api::ButtonCommand::Push.as_ref(),
        }
    }
}

impl sealed::Sealed for Button {}

impl EntityKind for Button {
    type Command = ButtonCommand;
    type Update = ButtonUpdate;

    fn parse_command(
        cmd_id: &str,
        _params: Map<String, Value>,
    ) -> Result<Self::Command, CommandError> {
        match uc_api::ButtonCommand::from_str(cmd_id) {
            Ok(uc_api::ButtonCommand::Push) => Ok(ButtonCommand::Push),
            Err(_) => Err(CommandError::unknown_command(cmd_id)),
        }
    }

    fn attributes(update: Self::Update) -> Map<String, Value> {
        let mut attributes = Map::new();
        if let Some(state) = update.state {
            let state = match state {
                ButtonState::Available => "AVAILABLE",
                ButtonState::Unavailable => UNAVAILABLE,
                ButtonState::Unknown => UNKNOWN,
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

    #[test]
    fn definition() {
        let entity = Button::entity("button-1", "Button");
        assert_eq!(
            serde_json::to_value(&entity.def).unwrap(),
            json!({
                "entity_id": "button-1",
                "entity_type": "button",
                "name": { "en": "Button" },
                "features": ["press"]
            })
        );
    }

    #[test]
    fn updates() {
        let attributes = |update: ButtonUpdate| Value::Object(Button::attributes(update));
        assert_eq!(attributes(ButtonUpdate::new()), json!({}));
        assert_eq!(
            attributes(ButtonState::Available.into()),
            json!({ "state": "AVAILABLE" })
        );
        assert_eq!(
            attributes(ButtonState::Unavailable.into()),
            json!({ "state": "UNAVAILABLE" })
        );
        assert_eq!(
            attributes(ButtonState::Unknown.into()),
            json!({ "state": "UNKNOWN" })
        );
    }

    #[test]
    fn commands() {
        assert_eq!(
            Button::parse_command("push", Map::new()),
            Ok(ButtonCommand::Push)
        );
        assert_eq!(
            Button::parse_command("press", Map::new()),
            Err(CommandError::NotImplemented(
                "unknown command: press".into()
            ))
        );
    }
}
