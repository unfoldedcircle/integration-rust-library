//! The light entity.

use std::str::FromStr;

use serde_json::{Map, Value};

use super::params::Params;
use super::{CommandError, Entity, EntityKind, STATE, UNAVAILABLE, UNKNOWN, rules, sealed};
use crate::Text;

/// A light source that can be switched, and possibly dimmed and coloured.
///
/// ```
/// use ucr_integration::entity::{Light, LightFeature, LightState, LightUpdate};
///
/// let lamp = Light::entity("light.desk", "Desk lamp")
///     .with_features([LightFeature::OnOff, LightFeature::Dim, LightFeature::ColorTemperature])
///     .with_color_temperature_steps(3)
///     .with_attributes(LightUpdate::new().state(LightState::On).brightness(128));
/// ```
#[derive(Debug, Clone, Copy)]
pub struct Light;

impl Light {
    /// Defines a light entity with the feature [`LightFeature::OnOff`].
    ///
    /// `id` identifies the entity in the driver and must not change, because the Remote stores
    /// it for every entity the user configured.
    pub fn entity(id: impl Into<String>, name: impl Into<Text>) -> Entity<Light> {
        Entity::<Light>::new(uc_api::EntityType::Light.as_ref(), id, name)
            .with_features([LightFeature::OnOff])
    }
}

impl Entity<Light> {
    /// Sets the features of the light, replacing the ones set before.
    #[must_use]
    pub fn with_features(mut self, features: impl IntoIterator<Item = LightFeature>) -> Self {
        self.def.features = features.into_iter().map(|f| f.name()).collect();
        self
    }

    /// Sets how many colour temperatures the light has, from 2 to 100. The default is 100.
    /// A lamp with three modes has 3: the temperatures 0, 50 and 100.
    #[must_use]
    pub fn with_color_temperature_steps(mut self, steps: u8) -> Self {
        let option = uc_api::LightOptionField::ColorTemperatureSteps.as_ref();
        self.def.options.insert(option.to_owned(), steps.into());
        self
    }
}

/// What a light can do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum LightFeature {
    /// It can be turned on and off. Every light has this feature.
    OnOff,
    /// It can be toggled by the device. Without this feature the Remote sends on or off
    /// depending on the state it knows.
    Toggle,
    /// It can be dimmed.
    Dim,
    /// Its colour can be set.
    Color,
    /// Its colour temperature can be set.
    ColorTemperature,
}

impl LightFeature {
    fn name(self) -> String {
        let feature = match self {
            Self::OnOff => uc_api::LightFeature::OnOff,
            Self::Toggle => uc_api::LightFeature::Toggle,
            Self::Dim => uc_api::LightFeature::Dim,
            Self::Color => uc_api::LightFeature::Color,
            Self::ColorTemperature => uc_api::LightFeature::ColorTemperature,
        };
        feature.as_ref().to_owned()
    }
}

/// The state of a light.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum LightState {
    /// The light is on.
    On,
    /// The light is off.
    Off,
    /// The light cannot be reached. The Remote shows it as inactive.
    Unavailable,
    /// The light can be reached, but its state is not known.
    Unknown,
}

/// A change of attributes of a light. Only what is set is reported.
///
/// ```
/// use ucr_integration::entity::{LightState, LightUpdate};
///
/// let update = LightUpdate::new().state(LightState::On).brightness(200).hue(120).saturation(255);
/// ```
///
/// A [`LightState`] can be used wherever an update is expected.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LightUpdate {
    state: Option<LightState>,
    brightness: Option<u8>,
    hue: Option<u16>,
    saturation: Option<u8>,
    color_temperature: Option<u8>,
}

impl LightUpdate {
    /// An update that changes nothing yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the state.
    #[must_use]
    pub fn state(mut self, state: LightState) -> Self {
        self.state = Some(state);
        self
    }

    /// Sets the brightness, from 0 to 255.
    #[must_use]
    pub fn brightness(mut self, brightness: u8) -> Self {
        self.brightness = Some(brightness);
        self
    }

    /// Sets the hue: the angle on the colour wheel, from 0 to 360 degrees. Larger values are
    /// reported as 360.
    #[must_use]
    pub fn hue(mut self, hue: u16) -> Self {
        self.hue = Some(hue.min(360));
        self
    }

    /// Sets the saturation of the colour, from 0 to 255.
    #[must_use]
    pub fn saturation(mut self, saturation: u8) -> Self {
        self.saturation = Some(saturation);
        self
    }

    /// Sets the colour temperature in percent: 0 is the coldest, 100 the warmest. Larger
    /// values are reported as 100.
    #[must_use]
    pub fn color_temperature(mut self, percent: u8) -> Self {
        self.color_temperature = Some(percent.min(100));
        self
    }
}

impl From<LightState> for LightUpdate {
    fn from(state: LightState) -> Self {
        Self::new().state(state)
    }
}

/// A command for a light.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum LightCommand {
    /// Turn the light on, and set what is given. A value that is `None` stays as it is.
    #[non_exhaustive]
    On {
        /// The brightness, from 0 to 255.
        brightness: Option<u8>,
        /// The hue, from 0 to 360 degrees. Sent together with the saturation.
        hue: Option<u16>,
        /// The saturation, from 0 to 255.
        saturation: Option<u8>,
        /// The colour temperature in percent: 0 is the coldest, 100 the warmest.
        color_temperature: Option<u8>,
    },
    /// Turn the light off.
    Off,
    /// Turn the light on if it is off, and off if it is on.
    Toggle,
}

impl LightCommand {
    /// The command id of the Integration API, as a Remote sends it, such as `on`: for log
    /// lines and error texts, also of a command the driver does not support. The name stays
    /// valid after the command is taken apart.
    pub fn name(&self) -> &'static str {
        use uc_api::LightCommand as Wire;
        match self {
            Self::On { .. } => Wire::On.as_ref(),
            Self::Off => Wire::Off.as_ref(),
            Self::Toggle => Wire::Toggle.as_ref(),
        }
    }
}

impl sealed::Sealed for Light {}

impl EntityKind for Light {
    type Command = LightCommand;
    type Update = LightUpdate;

    fn validate(_features: &[String], options: &Map<String, Value>) -> Result<(), String> {
        let steps = uc_api::LightOptionField::ColorTemperatureSteps.as_ref();
        rules::integer_in(options, steps, 2..=100)
    }

    fn parse_command(
        cmd_id: &str,
        params: Map<String, Value>,
    ) -> Result<Self::Command, CommandError> {
        let params = Params::new(params);
        let attribute = |attribute: uc_api::LightAttribute| attribute.as_ref().to_owned();
        match uc_api::LightCommand::from_str(cmd_id) {
            Ok(uc_api::LightCommand::On) => Ok(LightCommand::On {
                brightness: params
                    .integer(&attribute(uc_api::LightAttribute::Brightness), 0..=255)?,
                hue: params.integer(&attribute(uc_api::LightAttribute::Hue), 0..=360)?,
                saturation: params
                    .integer(&attribute(uc_api::LightAttribute::Saturation), 0..=255)?,
                color_temperature: params.integer(
                    &attribute(uc_api::LightAttribute::ColorTemperature),
                    0..=100,
                )?,
            }),
            Ok(uc_api::LightCommand::Off) => Ok(LightCommand::Off),
            Ok(uc_api::LightCommand::Toggle) => Ok(LightCommand::Toggle),
            Err(_) => Err(CommandError::unknown_command(cmd_id)),
        }
    }

    fn attributes(update: Self::Update) -> Map<String, Value> {
        let mut attributes = Map::new();
        let mut set = |attribute: uc_api::LightAttribute, value: Option<Value>| {
            if let Some(value) = value {
                attributes.insert(attribute.as_ref().to_owned(), value);
            }
        };
        let state = update.state.map(|state| match state {
            LightState::On => "ON",
            LightState::Off => "OFF",
            LightState::Unavailable => UNAVAILABLE,
            LightState::Unknown => UNKNOWN,
        });
        debug_assert_eq!(uc_api::LightAttribute::State.as_ref(), STATE);
        set(uc_api::LightAttribute::State, state.map(Value::from));
        set(
            uc_api::LightAttribute::Brightness,
            update.brightness.map(Value::from),
        );
        set(uc_api::LightAttribute::Hue, update.hue.map(Value::from));
        set(
            uc_api::LightAttribute::Saturation,
            update.saturation.map(Value::from),
        );
        set(
            uc_api::LightAttribute::ColorTemperature,
            update.color_temperature.map(Value::from),
        );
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
        let entity = Light::entity("light-1", "Light");
        assert_eq!(
            serde_json::to_value(&entity.def).unwrap(),
            json!({
                "entity_id": "light-1",
                "entity_type": "light",
                "name": { "en": "Light" },
                "features": ["on_off"]
            })
        );
        let entity = Light::entity("light-1", "Light")
            .with_features([
                LightFeature::OnOff,
                LightFeature::Toggle,
                LightFeature::Dim,
                LightFeature::Color,
                LightFeature::ColorTemperature,
            ])
            .with_color_temperature_steps(3);
        let def = serde_json::to_value(&entity.def).unwrap();
        assert_eq!(
            def["features"],
            json!(["on_off", "toggle", "dim", "color", "color_temperature"])
        );
        assert_eq!(def["options"], json!({ "color_temperature_steps": 3 }));
    }

    #[test]
    fn updates() {
        let attributes = |update: LightUpdate| Value::Object(Light::attributes(update));
        assert_eq!(attributes(LightUpdate::new()), json!({}));
        assert_eq!(
            attributes(LightUpdate::new().brightness(128)),
            json!({ "brightness": 128 })
        );
        let all = LightUpdate::new()
            .state(LightState::On)
            .brightness(255)
            .hue(400)
            .saturation(10)
            .color_temperature(200);
        assert_eq!(
            attributes(all),
            json!({ "state": "ON", "brightness": 255, "hue": 360, "saturation": 10, "color_temperature": 100 })
        );
        assert_eq!(
            attributes(LightState::Off.into()),
            json!({ "state": "OFF" })
        );
        assert_eq!(
            attributes(LightState::Unavailable.into()),
            json!({ "state": "UNAVAILABLE" })
        );
        assert_eq!(
            attributes(LightState::Unknown.into()),
            json!({ "state": "UNKNOWN" })
        );
    }

    #[test]
    fn commands() {
        let parse = |cmd_id, params: Value| Light::parse_command(cmd_id, map(params));
        assert_eq!(
            parse("on", json!({})),
            Ok(LightCommand::On {
                brightness: None,
                hue: None,
                saturation: None,
                color_temperature: None
            })
        );
        assert_eq!(
            parse(
                "on",
                json!({ "brightness": 128, "hue": 360, "saturation": 255, "color_temperature": 70 })
            ),
            Ok(LightCommand::On {
                brightness: Some(128),
                hue: Some(360),
                saturation: Some(255),
                color_temperature: Some(70)
            })
        );
        assert_eq!(parse("off", json!({})), Ok(LightCommand::Off));
        assert_eq!(
            parse("toggle", json!({ "unknown": true })),
            Ok(LightCommand::Toggle)
        );
        assert_eq!(
            parse("blink", json!({})),
            Err(CommandError::NotImplemented(
                "unknown command: blink".into()
            ))
        );

        for (name, value) in [
            ("brightness", json!(300)),
            ("hue", json!(361)),
            ("saturation", json!(-1)),
            ("color_temperature", json!(101)),
            ("brightness", json!("bright")),
        ] {
            assert_eq!(
                parse("on", json!({ name: value })),
                Err(CommandError::BadRequest(format!(
                    "invalid parameter: {name}"
                )))
            );
        }
    }
}
