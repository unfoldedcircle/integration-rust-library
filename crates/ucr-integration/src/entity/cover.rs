//! The cover entity.

use std::str::FromStr;

use serde_json::{Map, Value};

use super::params::Params;
use super::{CommandError, Entity, EntityKind, STATE, UNAVAILABLE, UNKNOWN, sealed};
use crate::Text;

/// Something that opens and closes: a blind, a curtain, a garage door.
///
/// ```
/// use ucr_integration::entity::{Cover, CoverDeviceClass, CoverFeature, CoverState, CoverUpdate};
///
/// let blind = Cover::entity("cover.office", "Office blind")
///     .with_features([CoverFeature::Open, CoverFeature::Close, CoverFeature::Stop, CoverFeature::Position])
///     .with_device_class(CoverDeviceClass::Blind)
///     .with_attributes(CoverUpdate::new().state(CoverState::Open).position(100));
/// ```
#[derive(Debug, Clone, Copy)]
pub struct Cover;

impl Cover {
    /// Defines a cover entity without features; set them with
    /// [`with_features`](Entity::<Cover>::with_features).
    ///
    /// `id` identifies the entity in the driver and must not change, because the Remote stores
    /// it for every entity the user configured.
    pub fn entity(id: impl Into<String>, name: impl Into<Text>) -> Entity<Cover> {
        Entity::new(uc_api::EntityType::Cover.as_ref(), id, name)
    }
}

impl Entity<Cover> {
    /// Sets the features of the cover, replacing the ones set before.
    #[must_use]
    pub fn with_features(mut self, features: impl IntoIterator<Item = CoverFeature>) -> Self {
        let name = |feature| {
            let feature = match feature {
                CoverFeature::Open => uc_api::CoverFeature::Open,
                CoverFeature::Close => uc_api::CoverFeature::Close,
                CoverFeature::Stop => uc_api::CoverFeature::Stop,
                CoverFeature::Position => uc_api::CoverFeature::Position,
            };
            feature.as_ref().to_owned()
        };
        self.def.features = features.into_iter().map(name).collect();
        self
    }

    /// Sets what kind of cover it is. The Remote may show another icon for it.
    #[must_use]
    pub fn with_device_class(mut self, class: CoverDeviceClass) -> Self {
        let class = match class {
            CoverDeviceClass::Blind => uc_api::CoverDeviceClass::Blind,
            CoverDeviceClass::Curtain => uc_api::CoverDeviceClass::Curtain,
            CoverDeviceClass::Garage => uc_api::CoverDeviceClass::Garage,
            CoverDeviceClass::Shade => uc_api::CoverDeviceClass::Shade,
            CoverDeviceClass::Door => uc_api::CoverDeviceClass::Door,
            CoverDeviceClass::Gate => uc_api::CoverDeviceClass::Gate,
            CoverDeviceClass::Window => uc_api::CoverDeviceClass::Window,
        };
        self.def.device_class = Some(class.as_ref().to_owned());
        self
    }
}

/// What a cover can do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum CoverFeature {
    /// It can be opened.
    Open,
    /// It can be closed.
    Close,
    /// Its movement can be stopped.
    Stop,
    /// It can be moved to a position.
    Position,
}

/// The kind of a cover.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum CoverDeviceClass {
    /// Window blinds or shutters.
    Blind,
    /// A curtain or drapes.
    Curtain,
    /// A garage door.
    Garage,
    /// A sun shade.
    Shade,
    /// A door that can be opened and closed.
    Door,
    /// A gate that can be opened and closed.
    Gate,
    /// A window that can be opened, closed or tilted.
    Window,
}

/// The state of a cover.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum CoverState {
    /// The cover is opening.
    Opening,
    /// The cover is open.
    Open,
    /// The cover is closing.
    Closing,
    /// The cover is closed.
    Closed,
    /// The cover cannot be reached. The Remote shows it as inactive.
    Unavailable,
    /// The cover can be reached, but its state is not known.
    Unknown,
}

/// A change of attributes of a cover. Only what is set is reported. A [`CoverState`] can be
/// used wherever an update is expected.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CoverUpdate {
    state: Option<CoverState>,
    position: Option<u8>,
}

impl CoverUpdate {
    /// An update that changes nothing yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the state.
    #[must_use]
    pub fn state(mut self, state: CoverState) -> Self {
        self.state = Some(state);
        self
    }

    /// Sets the position in percent: 0 is closed, 100 is open. Larger values are reported as
    /// 100.
    #[must_use]
    pub fn position(mut self, percent: u8) -> Self {
        self.position = Some(percent.min(100));
        self
    }
}

impl From<CoverState> for CoverUpdate {
    fn from(state: CoverState) -> Self {
        Self::new().state(state)
    }
}

/// A command for a cover.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum CoverCommand {
    /// Open the cover.
    Open,
    /// Close the cover.
    Close,
    /// Stop the cover where it is.
    Stop,
    /// Move the cover to the position in percent: 0 is closed, 100 is open.
    Position(u8),
}

impl CoverCommand {
    /// The command id of the Integration API, as a Remote sends it, such as `position`: for log
    /// lines and error texts, also of a command the driver does not support. The name stays
    /// valid after the command is taken apart.
    pub fn name(&self) -> &'static str {
        use uc_api::CoverCommand as Wire;
        match self {
            Self::Open => Wire::Open.as_ref(),
            Self::Close => Wire::Close.as_ref(),
            Self::Stop => Wire::Stop.as_ref(),
            Self::Position(_) => Wire::Position.as_ref(),
        }
    }
}

impl sealed::Sealed for Cover {}

impl EntityKind for Cover {
    type Command = CoverCommand;
    type Update = CoverUpdate;

    fn parse_command(
        cmd_id: &str,
        params: Map<String, Value>,
    ) -> Result<Self::Command, CommandError> {
        let params = Params::new(params);
        match uc_api::CoverCommand::from_str(cmd_id) {
            Ok(uc_api::CoverCommand::Open) => Ok(CoverCommand::Open),
            Ok(uc_api::CoverCommand::Close) => Ok(CoverCommand::Close),
            Ok(uc_api::CoverCommand::Stop) => Ok(CoverCommand::Stop),
            Ok(uc_api::CoverCommand::Position) => {
                let position = uc_api::CoverAttribute::Position.as_ref();
                Ok(CoverCommand::Position(
                    params.required_integer(position, 0..=100)?,
                ))
            }
            Err(_) => Err(CommandError::unknown_command(cmd_id)),
        }
    }

    fn attributes(update: Self::Update) -> Map<String, Value> {
        let mut attributes = Map::new();
        if let Some(state) = update.state {
            let state = match state {
                CoverState::Opening => "OPENING",
                CoverState::Open => "OPEN",
                CoverState::Closing => "CLOSING",
                CoverState::Closed => "CLOSED",
                CoverState::Unavailable => UNAVAILABLE,
                CoverState::Unknown => UNKNOWN,
            };
            attributes.insert(STATE.to_owned(), state.into());
        }
        if let Some(position) = update.position {
            let attribute = uc_api::CoverAttribute::Position.as_ref();
            attributes.insert(attribute.to_owned(), position.into());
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
        let entity = Cover::entity("cover-1", "Cover")
            .with_features([
                CoverFeature::Open,
                CoverFeature::Close,
                CoverFeature::Stop,
                CoverFeature::Position,
            ])
            .with_device_class(CoverDeviceClass::Garage);
        assert_eq!(
            serde_json::to_value(&entity.def).unwrap(),
            json!({
                "entity_id": "cover-1",
                "entity_type": "cover",
                "device_class": "garage",
                "name": { "en": "Cover" },
                "features": ["open", "close", "stop", "position"]
            })
        );
        for (class, name) in [
            (CoverDeviceClass::Blind, "blind"),
            (CoverDeviceClass::Curtain, "curtain"),
            (CoverDeviceClass::Shade, "shade"),
            (CoverDeviceClass::Door, "door"),
            (CoverDeviceClass::Gate, "gate"),
            (CoverDeviceClass::Window, "window"),
        ] {
            let def = Cover::entity("c", "C").with_device_class(class).def;
            assert_eq!(def.device_class.as_deref(), Some(name));
        }
    }

    #[test]
    fn updates() {
        let attributes = |update: CoverUpdate| Value::Object(Cover::attributes(update));
        assert_eq!(attributes(CoverUpdate::new()), json!({}));
        assert_eq!(
            attributes(CoverUpdate::new().state(CoverState::Opening).position(130)),
            json!({ "state": "OPENING", "position": 100 })
        );
        for (state, name) in [
            (CoverState::Open, "OPEN"),
            (CoverState::Closing, "CLOSING"),
            (CoverState::Closed, "CLOSED"),
            (CoverState::Unavailable, "UNAVAILABLE"),
            (CoverState::Unknown, "UNKNOWN"),
        ] {
            assert_eq!(attributes(state.into()), json!({ "state": name }));
        }
    }

    #[test]
    fn commands() {
        let parse = |cmd_id, params: Value| Cover::parse_command(cmd_id, map(params));
        assert_eq!(parse("open", json!({})), Ok(CoverCommand::Open));
        assert_eq!(parse("close", json!({})), Ok(CoverCommand::Close));
        assert_eq!(parse("stop", json!({})), Ok(CoverCommand::Stop));
        assert_eq!(
            parse("position", json!({ "position": 30 })),
            Ok(CoverCommand::Position(30))
        );
        assert_eq!(
            parse("position", json!({})),
            Err(CommandError::BadRequest(
                "missing parameter: position".into()
            ))
        );
        assert_eq!(
            parse("position", json!({ "position": 101 })),
            Err(CommandError::BadRequest(
                "invalid parameter: position".into()
            ))
        );
        assert!(matches!(
            parse("tilt", json!({})),
            Err(CommandError::NotImplemented(_))
        ));
    }
}
