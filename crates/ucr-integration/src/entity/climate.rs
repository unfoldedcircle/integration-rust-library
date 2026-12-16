//! The climate entity.

use std::str::FromStr;

use serde_json::{Map, Value};

use super::params::Params;
use super::{CommandError, Entity, EntityKind, STATE, UNAVAILABLE, UNKNOWN, rules, sealed};
use crate::Text;

/// A device that heats or cools: a thermostat, an air conditioner.
///
/// ```
/// use ucr_integration::entity::{Climate, ClimateFeature, ClimateUpdate, HvacMode, TemperatureUnit};
///
/// let thermostat = Climate::entity("climate.living", "Living room")
///     .with_features([ClimateFeature::OnOff, ClimateFeature::Heat, ClimateFeature::TargetTemperature])
///     .with_temperature_unit(TemperatureUnit::Celsius)
///     .with_temperature_range(5.0, 28.0)
///     .with_attributes(ClimateUpdate::new().mode(HvacMode::Heat).target_temperature(21.0));
/// ```
#[derive(Debug, Clone, Copy)]
pub struct Climate;

impl Climate {
    /// Defines a climate entity without features; set them with
    /// [`with_features`](Entity::<Climate>::with_features).
    ///
    /// `id` identifies the entity in the driver and must not change, because the Remote stores
    /// it for every entity the user configured.
    pub fn entity(id: impl Into<String>, name: impl Into<Text>) -> Entity<Climate> {
        Entity::new(uc_api::EntityType::Climate.as_ref(), id, name)
    }
}

impl Entity<Climate> {
    /// Sets the features of the device, replacing the ones set before.
    #[must_use]
    pub fn with_features(mut self, features: impl IntoIterator<Item = ClimateFeature>) -> Self {
        let name = |feature| {
            let feature = match feature {
                ClimateFeature::OnOff => uc_api::ClimateFeature::OnOff,
                ClimateFeature::Heat => uc_api::ClimateFeature::Heat,
                ClimateFeature::Cool => uc_api::ClimateFeature::Cool,
                ClimateFeature::CurrentTemperature => uc_api::ClimateFeature::CurrentTemperature,
                ClimateFeature::TargetTemperature => uc_api::ClimateFeature::TargetTemperature,
            };
            feature.as_ref().to_owned()
        };
        self.def.features = features.into_iter().map(name).collect();
        self
    }

    /// Sets the unit of the temperatures the driver reports and receives. Without it the
    /// Remote assumes the unit of its own settings.
    #[must_use]
    pub fn with_temperature_unit(self, unit: TemperatureUnit) -> Self {
        let unit = match unit {
            TemperatureUnit::Celsius => "CELSIUS",
            TemperatureUnit::Fahrenheit => "FAHRENHEIT",
        };
        self.option(uc_api::ClimateOptionField::TemperatureUnit, unit)
    }

    /// Sets by how much the Remote changes the target temperature per step. The defaults are
    /// 0.5 for Celsius and 1 for Fahrenheit.
    #[must_use]
    pub fn with_target_temperature_step(self, step: f64) -> Self {
        self.option(
            uc_api::ClimateOptionField::TargetTemperatureStep,
            rules::option_number(step),
        )
    }

    /// Sets the lowest and the highest target temperature the Remote offers. The defaults are
    /// 10 and 30.
    #[must_use]
    pub fn with_temperature_range(self, min: f64, max: f64) -> Self {
        self.option(
            uc_api::ClimateOptionField::MinTemperature,
            rules::option_number(min),
        )
        .option(
            uc_api::ClimateOptionField::MaxTemperature,
            rules::option_number(max),
        )
    }

    fn option(mut self, option: uc_api::ClimateOptionField, value: impl Into<Value>) -> Self {
        self.def
            .options
            .insert(option.as_ref().to_owned(), value.into());
        self
    }
}

/// What a climate device can do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ClimateFeature {
    /// It can be turned on and off.
    OnOff,
    /// It can heat.
    Heat,
    /// It can cool.
    Cool,
    /// It measures the current temperature.
    CurrentTemperature,
    /// It has a target temperature.
    TargetTemperature,
}

/// A unit of temperature.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum TemperatureUnit {
    /// Degrees Celsius.
    Celsius,
    /// Degrees Fahrenheit.
    Fahrenheit,
}

/// What a climate device is doing. It is the state of the entity, and the parameter of the
/// command that changes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum HvacMode {
    /// The device is off.
    Off,
    /// It heats.
    Heat,
    /// It cools.
    Cool,
    /// It heats or cools to stay in a temperature range.
    HeatCool,
    /// The fan runs without heating or cooling.
    Fan,
    /// It decides itself, for example by a schedule.
    Auto,
}

impl HvacMode {
    const ALL: [Self; 6] = [
        Self::Off,
        Self::Heat,
        Self::Cool,
        Self::HeatCool,
        Self::Fan,
        Self::Auto,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Off => "OFF",
            Self::Heat => "HEAT",
            Self::Cool => "COOL",
            Self::HeatCool => "HEAT_COOL",
            Self::Fan => "FAN",
            Self::Auto => "AUTO",
        }
    }
}

/// A change of attributes of a climate device. Only what is set is reported.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ClimateUpdate {
    state: Option<&'static str>,
    current_temperature: Option<f64>,
    target_temperature: Option<f64>,
}

impl ClimateUpdate {
    /// An update that changes nothing yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets what the device is doing, which is its state.
    #[must_use]
    pub fn mode(mut self, mode: HvacMode) -> Self {
        self.state = Some(mode.name());
        self
    }

    /// Reports that the device cannot be reached. The Remote shows it as inactive.
    #[must_use]
    pub fn unavailable(mut self) -> Self {
        self.state = Some(UNAVAILABLE);
        self
    }

    /// Reports that the device can be reached, but what it does is not known.
    #[must_use]
    pub fn unknown(mut self) -> Self {
        self.state = Some(UNKNOWN);
        self
    }

    /// Sets the measured temperature.
    #[must_use]
    pub fn current_temperature(mut self, temperature: f64) -> Self {
        self.current_temperature = Some(temperature);
        self
    }

    /// Sets the target temperature.
    #[must_use]
    pub fn target_temperature(mut self, temperature: f64) -> Self {
        self.target_temperature = Some(temperature);
        self
    }
}

impl From<HvacMode> for ClimateUpdate {
    fn from(mode: HvacMode) -> Self {
        Self::new().mode(mode)
    }
}

/// A command for a climate device.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum ClimateCommand {
    /// Turn the device on. Which mode it then has is up to the device.
    On,
    /// Turn the device off.
    Off,
    /// Set what the device does.
    #[non_exhaustive]
    HvacMode {
        /// The mode.
        mode: HvacMode,
        /// The target temperature to heat or cool to, if the Remote sets it with the mode. Meant
        /// for [`Heat`](HvacMode::Heat) and [`Cool`](HvacMode::Cool).
        temperature: Option<f64>,
    },
    /// Set the target temperature.
    TargetTemperature(f64),
}

impl ClimateCommand {
    /// The command id of the Integration API, as a Remote sends it, such as `hvac_mode`: for log
    /// lines and error texts, also of a command the driver does not support. The name stays
    /// valid after the command is taken apart.
    pub fn name(&self) -> &'static str {
        use uc_api::ClimateCommand as Wire;
        match self {
            Self::On => Wire::On.as_ref(),
            Self::Off => Wire::Off.as_ref(),
            Self::HvacMode { .. } => Wire::HvacMode.as_ref(),
            Self::TargetTemperature(_) => Wire::TargetTemperature.as_ref(),
        }
    }
}

impl sealed::Sealed for Climate {}

impl EntityKind for Climate {
    type Command = ClimateCommand;
    type Update = ClimateUpdate;

    fn validate(_features: &[String], options: &Map<String, Value>) -> Result<(), String> {
        use uc_api::ClimateOptionField as Option;
        let step = Option::TargetTemperatureStep.as_ref();
        let limits = [
            Option::MinTemperature.as_ref(),
            Option::MaxTemperature.as_ref(),
        ];
        rules::numbers(options, &[step, limits[0], limits[1]])?;
        // The documentation: "Smallest step size: 0.1".
        rules::at_least(options, step, 0.1)
    }

    fn parse_command(
        cmd_id: &str,
        params: Map<String, Value>,
    ) -> Result<Self::Command, CommandError> {
        let params = Params::new(params);
        match uc_api::ClimateCommand::from_str(cmd_id) {
            Ok(uc_api::ClimateCommand::On) => Ok(ClimateCommand::On),
            Ok(uc_api::ClimateCommand::Off) => Ok(ClimateCommand::Off),
            Ok(uc_api::ClimateCommand::HvacMode) => {
                let name = params.required_text("hvac_mode")?;
                let mode = HvacMode::ALL.into_iter().find(|mode| mode.name() == name);
                let invalid = || CommandError::BadRequest("invalid parameter: hvac_mode".into());
                Ok(ClimateCommand::HvacMode {
                    mode: mode.ok_or_else(invalid)?,
                    temperature: params.number("temperature")?,
                })
            }
            Ok(uc_api::ClimateCommand::TargetTemperature) => {
                let temperature = params.required_number("temperature")?;
                Ok(ClimateCommand::TargetTemperature(temperature))
            }
            Err(_) => Err(CommandError::unknown_command(cmd_id)),
        }
    }

    fn attributes(update: Self::Update) -> Map<String, Value> {
        let mut attributes = Map::new();
        if let Some(state) = update.state {
            attributes.insert(STATE.to_owned(), state.into());
        }
        if let Some(temperature) = update.current_temperature {
            let attribute = uc_api::ClimateAttribute::CurrentTemperature.as_ref();
            if let Some(value) = rules::attribute_number(attribute, temperature) {
                attributes.insert(attribute.to_owned(), value);
            }
        }
        if let Some(temperature) = update.target_temperature {
            let attribute = uc_api::ClimateAttribute::TargetTemperature.as_ref();
            if let Some(value) = rules::attribute_number(attribute, temperature) {
                attributes.insert(attribute.to_owned(), value);
            }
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
        let entity = Climate::entity("climate-1", "Climate")
            .with_features([
                ClimateFeature::OnOff,
                ClimateFeature::Heat,
                ClimateFeature::Cool,
                ClimateFeature::CurrentTemperature,
                ClimateFeature::TargetTemperature,
            ])
            .with_temperature_unit(TemperatureUnit::Fahrenheit)
            .with_target_temperature_step(1.0)
            .with_temperature_range(50.0, 86.0);
        assert_eq!(
            serde_json::to_value(&entity.def).unwrap(),
            json!({
                "entity_id": "climate-1",
                "entity_type": "climate",
                "name": { "en": "Climate" },
                "features": ["on_off", "heat", "cool", "current_temperature", "target_temperature"],
                "options": {
                    "temperature_unit": "FAHRENHEIT",
                    "target_temperature_step": 1.0,
                    "min_temperature": 50.0,
                    "max_temperature": 86.0
                }
            })
        );
        let celsius = Climate::entity("c", "C").with_temperature_unit(TemperatureUnit::Celsius);
        assert_eq!(celsius.def.options["temperature_unit"], "CELSIUS");
    }

    #[test]
    fn updates() {
        let attributes = |update: ClimateUpdate| Value::Object(Climate::attributes(update));
        assert_eq!(attributes(ClimateUpdate::new()), json!({}));
        assert_eq!(
            attributes(
                ClimateUpdate::new()
                    .mode(HvacMode::HeatCool)
                    .current_temperature(20.5)
                    .target_temperature(21.0)
            ),
            json!({ "state": "HEAT_COOL", "current_temperature": 20.5, "target_temperature": 21.0 })
        );
        for mode in HvacMode::ALL {
            assert_eq!(attributes(mode.into()), json!({ "state": mode.name() }));
        }
        assert_eq!(
            attributes(ClimateUpdate::new().unavailable()),
            json!({ "state": "UNAVAILABLE" })
        );
        assert_eq!(
            attributes(ClimateUpdate::new().unknown()),
            json!({ "state": "UNKNOWN" })
        );
    }

    #[test]
    fn commands() {
        let parse = |cmd_id, params: Value| Climate::parse_command(cmd_id, map(params));
        assert_eq!(parse("on", json!({})), Ok(ClimateCommand::On));
        assert_eq!(parse("off", json!({})), Ok(ClimateCommand::Off));
        assert_eq!(
            parse("hvac_mode", json!({ "hvac_mode": "COOL" })),
            Ok(ClimateCommand::HvacMode {
                mode: HvacMode::Cool,
                temperature: None
            })
        );
        assert_eq!(
            parse(
                "hvac_mode",
                json!({ "hvac_mode": "HEAT", "temperature": 23 })
            ),
            Ok(ClimateCommand::HvacMode {
                mode: HvacMode::Heat,
                temperature: Some(23.0)
            })
        );
        assert_eq!(
            parse("target_temperature", json!({ "temperature": 21.5 })),
            Ok(ClimateCommand::TargetTemperature(21.5))
        );
        for (cmd_id, params, error) in [
            ("hvac_mode", json!({}), "missing parameter: hvac_mode"),
            (
                "hvac_mode",
                json!({ "hvac_mode": "DRY" }),
                "invalid parameter: hvac_mode",
            ),
            (
                "target_temperature",
                json!({}),
                "missing parameter: temperature",
            ),
            (
                "target_temperature",
                json!({ "temperature": "warm" }),
                "invalid parameter: temperature",
            ),
        ] {
            assert_eq!(
                parse(cmd_id, params),
                Err(CommandError::BadRequest(error.into()))
            );
        }
        assert!(matches!(
            parse("fan_mode", json!({})),
            Err(CommandError::NotImplemented(_))
        ));
    }
}
