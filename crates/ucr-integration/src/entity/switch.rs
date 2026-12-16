//! The switch entity.

use std::str::FromStr;

use serde_json::{Map, Value};

use super::{CommandError, Entity, EntityKind, STATE, UNAVAILABLE, UNKNOWN, sealed};
use crate::Text;

/// Something that can be turned on and off, and whose state can usually be read.
///
/// For a light source, the light entity is the better choice.
///
/// ```
/// use ucr_integration::entity::{Switch, SwitchDeviceClass, SwitchFeature};
///
/// let outlet = Switch::entity("switch.outlet", "Outlet")
///     .with_features([SwitchFeature::OnOff, SwitchFeature::Toggle])
///     .with_device_class(SwitchDeviceClass::Outlet);
/// ```
#[derive(Debug, Clone, Copy)]
pub struct Switch;

impl Switch {
    /// Defines a switch entity with the feature [`SwitchFeature::OnOff`].
    ///
    /// `id` identifies the entity in the driver and must not change, because the Remote stores
    /// it for every entity the user configured.
    pub fn entity(id: impl Into<String>, name: impl Into<Text>) -> Entity<Switch> {
        Entity::<Switch>::new(uc_api::EntityType::Switch.as_ref(), id, name)
            .with_features([SwitchFeature::OnOff])
    }
}

impl Entity<Switch> {
    /// Sets the features of the switch, replacing the ones set before.
    #[must_use]
    pub fn with_features(mut self, features: impl IntoIterator<Item = SwitchFeature>) -> Self {
        self.def.features = features.into_iter().map(|f| f.name()).collect();
        self
    }

    /// Sets what kind of switch it is. The Remote may show another icon for it.
    #[must_use]
    pub fn with_device_class(mut self, class: SwitchDeviceClass) -> Self {
        let class = match class {
            SwitchDeviceClass::Outlet => uc_api::SwitchDeviceClass::Outlet,
            SwitchDeviceClass::Switch => uc_api::SwitchDeviceClass::Switch,
        };
        self.def.device_class = Some(class.as_ref().to_owned());
        self
    }

    /// Sets whether the state of the switch can be read. The default is that it can.
    ///
    /// For a switch that is not readable the Remote has to assume the state or ask the user.
    #[must_use]
    pub fn with_readable(mut self, readable: bool) -> Self {
        let option = uc_api::SwitchOptionField::Readable.as_ref().to_owned();
        self.def.options.insert(option, readable.into());
        self
    }
}

/// What a switch can do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum SwitchFeature {
    /// It can be turned on and off. Every switch has this feature.
    OnOff,
    /// It can be toggled by the device. Without this feature the Remote sends on or off
    /// depending on the state it knows.
    Toggle,
}

impl SwitchFeature {
    fn name(self) -> String {
        let feature = match self {
            Self::OnOff => uc_api::SwitchFeature::OnOff,
            Self::Toggle => uc_api::SwitchFeature::Toggle,
        };
        feature.as_ref().to_owned()
    }
}

/// The kind of a switch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum SwitchDeviceClass {
    /// A switchable power outlet.
    Outlet,
    /// A generic switch.
    Switch,
}

/// The state of a switch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum SwitchState {
    /// The switch is on.
    On,
    /// The switch is off.
    Off,
    /// The switch cannot be reached. The Remote shows it as inactive.
    Unavailable,
    /// The switch can be reached, but its state is not known.
    Unknown,
}

impl SwitchState {
    fn value(self) -> &'static str {
        match self {
            Self::On => "ON",
            Self::Off => "OFF",
            Self::Unavailable => UNAVAILABLE,
            Self::Unknown => UNKNOWN,
        }
    }
}

/// A change of the attributes of a switch. A switch has one attribute, its state, so a
/// [`SwitchState`] can be used wherever an update is expected.
///
/// ```
/// use ucr_integration::entity::{SwitchState, SwitchUpdate};
///
/// let update = SwitchUpdate::new().state(SwitchState::On);
/// let same: SwitchUpdate = SwitchState::On.into();
/// assert_eq!(update, same);
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SwitchUpdate {
    state: Option<SwitchState>,
}

impl SwitchUpdate {
    /// An update that changes nothing yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the state.
    #[must_use]
    pub fn state(mut self, state: SwitchState) -> Self {
        self.state = Some(state);
        self
    }
}

impl From<SwitchState> for SwitchUpdate {
    fn from(state: SwitchState) -> Self {
        Self::new().state(state)
    }
}

/// A command for a switch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum SwitchCommand {
    /// Turn the switch on.
    On,
    /// Turn the switch off.
    Off,
    /// Turn the switch on if it is off, and off if it is on.
    Toggle,
}

impl SwitchCommand {
    /// The command id of the Integration API, as a Remote sends it, such as `toggle`: for log
    /// lines and error texts, also of a command the driver does not support. The name stays
    /// valid after the command is taken apart.
    pub fn name(&self) -> &'static str {
        use uc_api::SwitchCommand as Wire;
        match self {
            Self::On => Wire::On.as_ref(),
            Self::Off => Wire::Off.as_ref(),
            Self::Toggle => Wire::Toggle.as_ref(),
        }
    }
}

impl sealed::Sealed for Switch {}

impl EntityKind for Switch {
    type Command = SwitchCommand;
    type Update = SwitchUpdate;

    fn parse_command(
        cmd_id: &str,
        _params: Map<String, Value>,
    ) -> Result<Self::Command, CommandError> {
        match uc_api::SwitchCommand::from_str(cmd_id) {
            Ok(uc_api::SwitchCommand::On) => Ok(SwitchCommand::On),
            Ok(uc_api::SwitchCommand::Off) => Ok(SwitchCommand::Off),
            Ok(uc_api::SwitchCommand::Toggle) => Ok(SwitchCommand::Toggle),
            Err(_) => Err(CommandError::unknown_command(cmd_id)),
        }
    }

    fn attributes(update: Self::Update) -> Map<String, Value> {
        let mut attributes = Map::new();
        if let Some(state) = update.state {
            attributes.insert(STATE.to_owned(), state.value().into());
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
        let entity = Switch::entity("switch-1", "Switch");
        assert_eq!(
            serde_json::to_value(&entity.def).unwrap(),
            json!({
                "entity_id": "switch-1",
                "entity_type": "switch",
                "name": { "en": "Switch" },
                "features": ["on_off"]
            })
        );

        let entity = Switch::entity("switch-1", "Switch")
            .with_features([SwitchFeature::OnOff, SwitchFeature::Toggle])
            .with_device_class(SwitchDeviceClass::Outlet)
            .with_readable(false)
            .with_attributes(SwitchState::Off);
        let def = serde_json::to_value(&entity.def).unwrap();
        assert_eq!(def["features"], json!(["on_off", "toggle"]));
        assert_eq!(def["device_class"], "outlet");
        assert_eq!(def["options"], json!({ "readable": false }));
        assert_eq!(Value::Object(entity.attributes), json!({ "state": "OFF" }));

        let def = Switch::entity("s", "S")
            .with_device_class(SwitchDeviceClass::Switch)
            .def;
        assert_eq!(def.device_class.as_deref(), Some("switch"));
    }

    #[test]
    fn updates() {
        let attributes = |update: SwitchUpdate| Value::Object(Switch::attributes(update));
        assert_eq!(attributes(SwitchUpdate::new()), json!({}));
        assert_eq!(attributes(SwitchState::On.into()), json!({ "state": "ON" }));
        assert_eq!(
            attributes(SwitchState::Off.into()),
            json!({ "state": "OFF" })
        );
        assert_eq!(
            attributes(SwitchState::Unavailable.into()),
            json!({ "state": "UNAVAILABLE" })
        );
        assert_eq!(
            attributes(SwitchState::Unknown.into()),
            json!({ "state": "UNKNOWN" })
        );
    }

    #[test]
    fn commands() {
        let parse = |cmd_id| Switch::parse_command(cmd_id, Map::new());
        assert_eq!(parse("on"), Ok(SwitchCommand::On));
        assert_eq!(parse("off"), Ok(SwitchCommand::Off));
        assert_eq!(parse("toggle"), Ok(SwitchCommand::Toggle));
        assert_eq!(
            parse("fly"),
            Err(CommandError::NotImplemented("unknown command: fly".into()))
        );
    }
}
