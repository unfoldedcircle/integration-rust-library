//! The select entity.

use std::str::FromStr;

use serde_json::{Map, Value};

use super::params::Params;
use super::{CommandError, Entity, EntityKind, STATE, UNAVAILABLE, UNKNOWN, sealed};
use crate::Text;

/// A choice of one option from a list: an input source, a sound mode, a scene.
///
/// The options and the selected one are attributes, so they can change while the driver runs.
///
/// ```
/// use ucr_integration::entity::{Select, SelectState, SelectUpdate};
///
/// let input = Select::entity("select.input", "Input").with_attributes(
///     SelectUpdate::new()
///         .state(SelectState::On)
///         .options(["HDMI 1", "HDMI 2", "TV"])
///         .current_option("HDMI 1"),
/// );
/// ```
#[derive(Debug, Clone, Copy)]
pub struct Select;

impl Select {
    /// Defines a select entity.
    ///
    /// `id` identifies the entity in the driver and must not change, because the Remote stores
    /// it for every entity the user configured.
    pub fn entity(id: impl Into<String>, name: impl Into<Text>) -> Entity<Select> {
        Entity::new(uc_api::EntityType::Select.as_ref(), id, name)
    }
}

/// The state of a select entity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum SelectState {
    /// An option can be selected.
    On,
    /// The device cannot be reached. The Remote shows the entity as inactive.
    Unavailable,
    /// The device can be reached, but the state is not known.
    Unknown,
}

/// A change of attributes of a select entity. Only what is set is reported.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SelectUpdate {
    state: Option<SelectState>,
    current_option: Option<String>,
    options: Option<Vec<String>>,
}

impl SelectUpdate {
    /// An update that changes nothing yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the state.
    #[must_use]
    pub fn state(mut self, state: SelectState) -> Self {
        self.state = Some(state);
        self
    }

    /// Sets the option that is selected.
    #[must_use]
    pub fn current_option(mut self, option: impl Into<String>) -> Self {
        self.current_option = Some(option.into());
        self
    }

    /// Sets the options to choose from.
    #[must_use]
    pub fn options<S: Into<String>>(mut self, options: impl IntoIterator<Item = S>) -> Self {
        self.options = Some(options.into_iter().map(Into::into).collect());
        self
    }
}

impl From<SelectState> for SelectUpdate {
    fn from(state: SelectState) -> Self {
        Self::new().state(state)
    }
}

/// A command for a select entity.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum SelectCommand {
    /// Select the given option, which is one of the options of the entity.
    Option(String),
    /// Select the first option.
    First,
    /// Select the last option.
    Last,
    /// Select the option after the current one.
    #[non_exhaustive]
    Next {
        /// Whether to continue with the first option after the last one.
        cycle: bool,
    },
    /// Select the option before the current one.
    #[non_exhaustive]
    Previous {
        /// Whether to continue with the last option before the first one.
        cycle: bool,
    },
}

impl SelectCommand {
    /// The command id of the Integration API, as a Remote sends it, such as `select_next`: for log
    /// lines and error texts, also of a command the driver does not support. The name stays
    /// valid after the command is taken apart.
    pub fn name(&self) -> &'static str {
        use uc_api::SelectCommand as Wire;
        match self {
            Self::Option(_) => Wire::SelectOption.as_ref(),
            Self::First => Wire::SelectFirst.as_ref(),
            Self::Last => Wire::SelectLast.as_ref(),
            Self::Next { .. } => Wire::SelectNext.as_ref(),
            Self::Previous { .. } => Wire::SelectPrevious.as_ref(),
        }
    }
}

impl sealed::Sealed for Select {}

impl EntityKind for Select {
    type Command = SelectCommand;
    type Update = SelectUpdate;

    fn parse_command(
        cmd_id: &str,
        params: Map<String, Value>,
    ) -> Result<Self::Command, CommandError> {
        let params = Params::new(params);
        // The Remote cycles unless it says otherwise.
        let cycle = || params.flag("cycle").map(|cycle| cycle.unwrap_or(true));
        match uc_api::SelectCommand::from_str(cmd_id) {
            Ok(uc_api::SelectCommand::SelectOption) => Ok(SelectCommand::Option(
                params.required_text("option")?.to_owned(),
            )),
            Ok(uc_api::SelectCommand::SelectFirst) => Ok(SelectCommand::First),
            Ok(uc_api::SelectCommand::SelectLast) => Ok(SelectCommand::Last),
            Ok(uc_api::SelectCommand::SelectNext) => Ok(SelectCommand::Next { cycle: cycle()? }),
            Ok(uc_api::SelectCommand::SelectPrevious) => {
                Ok(SelectCommand::Previous { cycle: cycle()? })
            }
            Err(_) => Err(CommandError::unknown_command(cmd_id)),
        }
    }

    fn attributes(update: Self::Update) -> Map<String, Value> {
        let mut attributes = Map::new();
        if let Some(state) = update.state {
            let state = match state {
                SelectState::On => "ON",
                SelectState::Unavailable => UNAVAILABLE,
                SelectState::Unknown => UNKNOWN,
            };
            attributes.insert(STATE.to_owned(), state.into());
        }
        if let Some(option) = update.current_option {
            let attribute = uc_api::SelectAttribute::CurrentOption.as_ref();
            attributes.insert(attribute.to_owned(), option.into());
        }
        if let Some(options) = update.options {
            let attribute = uc_api::SelectAttribute::Options.as_ref();
            attributes.insert(attribute.to_owned(), options.into());
        }
        attributes
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::entity::params::tests::map;

    #[test]
    fn definition() {
        let entity = Select::entity("select-1", "Select");
        assert_eq!(
            serde_json::to_value(&entity.def).unwrap(),
            json!({
                "entity_id": "select-1",
                "entity_type": "select",
                "name": { "en": "Select" },
                "features": []
            })
        );
    }

    #[test]
    fn updates() {
        let attributes = |update: SelectUpdate| Value::Object(Select::attributes(update));
        assert_eq!(attributes(SelectUpdate::new()), json!({}));
        assert_eq!(
            attributes(
                SelectUpdate::new()
                    .state(SelectState::On)
                    .options(["HDMI 1", "HDMI 2"])
                    .current_option("HDMI 2")
            ),
            json!({ "state": "ON", "options": ["HDMI 1", "HDMI 2"], "current_option": "HDMI 2" })
        );
        assert_eq!(
            attributes(SelectState::Unavailable.into()),
            json!({ "state": "UNAVAILABLE" })
        );
        assert_eq!(
            attributes(SelectState::Unknown.into()),
            json!({ "state": "UNKNOWN" })
        );
    }

    #[test]
    fn commands() {
        let parse = |cmd_id, params: Value| Select::parse_command(cmd_id, map(params));
        assert_eq!(
            parse("select_option", json!({ "option": "HDMI 2" })),
            Ok(SelectCommand::Option("HDMI 2".into()))
        );
        assert_eq!(parse("select_first", json!({})), Ok(SelectCommand::First));
        assert_eq!(parse("select_last", json!({})), Ok(SelectCommand::Last));
        assert_eq!(
            parse("select_next", json!({})),
            Ok(SelectCommand::Next { cycle: true })
        );
        assert_eq!(
            parse("select_next", json!({ "cycle": false })),
            Ok(SelectCommand::Next { cycle: false })
        );
        assert_eq!(
            parse("select_previous", json!({ "cycle": true })),
            Ok(SelectCommand::Previous { cycle: true })
        );
        assert_eq!(
            parse("select_option", json!({})),
            Err(CommandError::BadRequest("missing parameter: option".into()))
        );
        assert_eq!(
            parse("select_next", json!({ "cycle": "yes" })),
            Err(CommandError::BadRequest("invalid parameter: cycle".into()))
        );
        assert!(matches!(
            parse("select", json!({})),
            Err(CommandError::NotImplemented(_))
        ));
    }
}
