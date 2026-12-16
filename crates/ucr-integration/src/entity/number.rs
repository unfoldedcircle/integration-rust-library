//! The number entity.

use std::str::FromStr;

use serde_json::{Map, Value};

use super::params::Params;
use super::{CommandError, Entity, EntityKind, STATE, UNAVAILABLE, UNKNOWN, rules, sealed};
use crate::Text;

/// A numeric setting of a device: a volume offset, a timer, a threshold.
///
/// ```
/// use ucr_integration::entity::{Number, NumberDeviceClass, NumberDisplayMode, NumberState, NumberUpdate};
///
/// let bass = Number::entity("number.bass", "Bass")
///     .with_device_class(NumberDeviceClass::AudioLevel)
///     .with_range(Some(-10.0), Some(10.0))
///     .with_step(0.5)
///     .with_decimals(1)
///     .with_display_mode(NumberDisplayMode::Slider)
///     .with_attributes(NumberUpdate::new().state(NumberState::On).value(0.0));
/// ```
#[derive(Debug, Clone, Copy)]
pub struct Number;

impl Number {
    /// Defines a number entity with the feature [`NumberFeature::Value`].
    ///
    /// `id` identifies the entity in the driver and must not change, because the Remote stores
    /// it for every entity the user configured.
    pub fn entity(id: impl Into<String>, name: impl Into<Text>) -> Entity<Number> {
        Entity::<Number>::new(uc_api::EntityType::Number.as_ref(), id, name)
            .with_features([NumberFeature::Value])
    }
}

impl Entity<Number> {
    /// Sets the features of the entity, replacing the ones set before.
    #[must_use]
    pub fn with_features(mut self, features: impl IntoIterator<Item = NumberFeature>) -> Self {
        let name = |feature| {
            let feature = match feature {
                NumberFeature::Value => uc_api::NumberFeature::Value,
                NumberFeature::Transition => uc_api::NumberFeature::Transition,
            };
            feature.as_ref().to_owned()
        };
        self.def.features = features.into_iter().map(name).collect();
        self
    }

    /// Sets what the number is. It decides the default unit and how the Remote shows the
    /// value.
    #[must_use]
    pub fn with_device_class(mut self, class: NumberDeviceClass) -> Self {
        let class = match class {
            NumberDeviceClass::AudioLevel => uc_api::NumberDeviceClass::AudioLevel,
            NumberDeviceClass::Battery => uc_api::NumberDeviceClass::Battery,
            NumberDeviceClass::Current => uc_api::NumberDeviceClass::Current,
            NumberDeviceClass::Duration => uc_api::NumberDeviceClass::Duration,
            NumberDeviceClass::Energy => uc_api::NumberDeviceClass::Energy,
            NumberDeviceClass::Humidity => uc_api::NumberDeviceClass::Humidity,
            NumberDeviceClass::Illuminance => uc_api::NumberDeviceClass::Illuminance,
            NumberDeviceClass::Power => uc_api::NumberDeviceClass::Power,
            NumberDeviceClass::Temperature => uc_api::NumberDeviceClass::Temperature,
            NumberDeviceClass::Voltage => uc_api::NumberDeviceClass::Voltage,
        };
        self.def.device_class = Some(class.as_ref().to_owned());
        self
    }

    /// Sets the smallest and the largest value, both inclusive. `None` means no limit. The
    /// defaults are 0 and 100.
    #[must_use]
    pub fn with_range(self, min: Option<f64>, max: Option<f64>) -> Self {
        let limit = |limit: Option<f64>| limit.map_or(Value::Null, rules::option_number);
        self.option(uc_api::NumberOptionField::Min, limit(min))
            .option(uc_api::NumberOptionField::Max, limit(max))
    }

    /// Sets the distance between two values, which is also by how much the Remote increments
    /// and decrements. It must be greater than 0; the default is 1.
    #[must_use]
    pub fn with_step(self, step: f64) -> Self {
        self.option(uc_api::NumberOptionField::Step, rules::option_number(step))
    }

    /// Sets how many decimal places the Remote shows, from 0 to 6.
    #[must_use]
    pub fn with_decimals(self, decimals: u8) -> Self {
        self.option(uc_api::NumberOptionField::Decimals, decimals)
    }

    /// Sets the unit shown next to the value, instead of the one of the device class.
    #[must_use]
    pub fn with_unit(self, unit: impl Into<String>) -> Self {
        self.option(uc_api::NumberOptionField::Unit, unit.into())
    }

    /// Sets how the Remote should present the number.
    #[must_use]
    pub fn with_display_mode(self, mode: NumberDisplayMode) -> Self {
        let mode = match mode {
            NumberDisplayMode::Auto => uc_api::NumberDisplayMode::Auto,
            NumberDisplayMode::Slider => uc_api::NumberDisplayMode::Slider,
            NumberDisplayMode::Stepper => uc_api::NumberDisplayMode::Stepper,
        };
        self.option(uc_api::NumberOptionField::DisplayMode, mode.as_ref())
    }

    /// Sets whether the value can be read from the device. The default is that it can. For a
    /// number that is not readable the driver reports no value.
    #[must_use]
    pub fn with_readable(self, readable: bool) -> Self {
        self.option(uc_api::NumberOptionField::Readable, readable)
    }

    fn option(mut self, option: uc_api::NumberOptionField, value: impl Into<Value>) -> Self {
        self.def
            .options
            .insert(option.as_ref().to_owned(), value.into());
        self
    }
}

/// What a number entity can do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum NumberFeature {
    /// Its value can be read and set. Every number entity has this feature.
    Value,
    /// The device can take a given time to reach a new value.
    Transition,
}

/// What a number is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum NumberDeviceClass {
    /// An audio level in decibel, such as a volume or a tone control.
    AudioLevel,
    /// A battery charge in percent.
    Battery,
    /// An electrical current in ampere.
    Current,
    /// A time span, in seconds unless another unit is set.
    Duration,
    /// Energy in kilowatt-hours.
    Energy,
    /// Humidity in percent.
    Humidity,
    /// Illuminance in lux.
    Illuminance,
    /// Power in watt.
    Power,
    /// A temperature.
    Temperature,
    /// A voltage in volt.
    Voltage,
}

/// How the Remote should present a number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum NumberDisplayMode {
    /// The Remote decides from the range of the value.
    Auto,
    /// As a slider. Needs a smallest and a largest value.
    Slider,
    /// As a field with buttons to increment and decrement.
    Stepper,
}

/// The state of a number entity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum NumberState {
    /// The value can be set.
    On,
    /// The device cannot be reached. The Remote shows the entity as inactive.
    Unavailable,
    /// The device can be reached, but the state is not known.
    Unknown,
}

/// A change of attributes of a number entity. Only what is set is reported.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NumberUpdate {
    state: Option<NumberState>,
    /// `Some(None)`: the entity has no value.
    value: Option<Option<f64>>,
}

impl NumberUpdate {
    /// An update that changes nothing yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the state.
    #[must_use]
    pub fn state(mut self, state: NumberState) -> Self {
        self.state = Some(state);
        self
    }

    /// Sets the value.
    #[must_use]
    pub fn value(mut self, value: f64) -> Self {
        self.value = Some(Some(value));
        self
    }

    /// Reports that there is no value at the moment.
    #[must_use]
    pub fn no_value(mut self) -> Self {
        self.value = Some(None);
        self
    }
}

impl From<NumberState> for NumberUpdate {
    fn from(state: NumberState) -> Self {
        Self::new().state(state)
    }
}

/// A command for a number entity.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum NumberCommand {
    /// Set the value.
    #[non_exhaustive]
    SetValue {
        /// The new value, within the range of the entity.
        value: f64,
        /// The time to take to reach the value, in milliseconds, if the entity has the feature
        /// [`NumberFeature::Transition`].
        duration: Option<u64>,
    },
    /// Increase the value.
    #[non_exhaustive]
    Increment {
        /// By how much; `None` means by the step of the entity.
        step: Option<f64>,
    },
    /// Decrease the value.
    #[non_exhaustive]
    Decrement {
        /// By how much; `None` means by the step of the entity.
        step: Option<f64>,
    },
}

impl NumberCommand {
    /// The command id of the Integration API, as a Remote sends it, such as `set_value`: for log
    /// lines and error texts, also of a command the driver does not support. The name stays
    /// valid after the command is taken apart.
    pub fn name(&self) -> &'static str {
        use uc_api::NumberCommand as Wire;
        match self {
            Self::SetValue { .. } => Wire::SetValue.as_ref(),
            Self::Increment { .. } => Wire::Increment.as_ref(),
            Self::Decrement { .. } => Wire::Decrement.as_ref(),
        }
    }
}

impl sealed::Sealed for Number {}

impl EntityKind for Number {
    type Command = NumberCommand;
    type Update = NumberUpdate;

    fn validate(_features: &[String], options: &Map<String, Value>) -> Result<(), String> {
        use uc_api::NumberOptionField as Option;
        let (min, max, step) = (
            Option::Min.as_ref(),
            Option::Max.as_ref(),
            Option::Step.as_ref(),
        );
        rules::numbers(options, &[min, max, step])?;
        // The documentation: "must be greater than 0. Smallest step size: 0.000001".
        rules::at_least(options, step, 0.000_001)?;
        rules::integer_in(options, Option::Decimals.as_ref(), 0..=6)
    }

    fn parse_command(
        cmd_id: &str,
        params: Map<String, Value>,
    ) -> Result<Self::Command, CommandError> {
        let params = Params::new(params);
        match uc_api::NumberCommand::from_str(cmd_id) {
            Ok(uc_api::NumberCommand::SetValue) => Ok(NumberCommand::SetValue {
                value: params.required_number("value")?,
                duration: params.integer("duration", 0..=i64::MAX)?,
            }),
            Ok(uc_api::NumberCommand::Increment) => Ok(NumberCommand::Increment {
                step: params.number("step")?,
            }),
            Ok(uc_api::NumberCommand::Decrement) => Ok(NumberCommand::Decrement {
                step: params.number("step")?,
            }),
            Err(_) => Err(CommandError::unknown_command(cmd_id)),
        }
    }

    fn attributes(update: Self::Update) -> Map<String, Value> {
        let mut attributes = Map::new();
        if let Some(state) = update.state {
            let state = match state {
                NumberState::On => "ON",
                NumberState::Unavailable => UNAVAILABLE,
                NumberState::Unknown => UNKNOWN,
            };
            attributes.insert(STATE.to_owned(), state.into());
        }
        if let Some(value) = update.value {
            let attribute = uc_api::NumberAttribute::Value.as_ref();
            let value = match value {
                Some(number) => rules::attribute_number(attribute, number),
                None => Some(Value::Null),
            };
            if let Some(value) = value {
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
        let entity = Number::entity("number-1", "Number");
        assert_eq!(
            serde_json::to_value(&entity.def).unwrap(),
            json!({
                "entity_id": "number-1",
                "entity_type": "number",
                "name": { "en": "Number" },
                "features": ["value"]
            })
        );
        let entity = Number::entity("number-1", "Number")
            .with_features([NumberFeature::Value, NumberFeature::Transition])
            .with_device_class(NumberDeviceClass::AudioLevel)
            .with_range(Some(-10.0), None)
            .with_step(0.5)
            .with_decimals(1)
            .with_unit("dB")
            .with_display_mode(NumberDisplayMode::Stepper)
            .with_readable(false);
        let def = serde_json::to_value(&entity.def).unwrap();
        assert_eq!(def["features"], json!(["value", "transition"]));
        assert_eq!(def["device_class"], "audio_level");
        assert_eq!(
            def["options"],
            json!({
                "min": -10.0, "max": null, "step": 0.5, "decimals": 1, "unit": "dB",
                "display_mode": "stepper", "readable": false
            })
        );
        for (mode, name) in [
            (NumberDisplayMode::Auto, "auto"),
            (NumberDisplayMode::Slider, "slider"),
        ] {
            let def = Number::entity("n", "N").with_display_mode(mode).def;
            assert_eq!(def.options["display_mode"], name);
        }
        for (class, name) in [
            (NumberDeviceClass::Battery, "battery"),
            (NumberDeviceClass::Current, "current"),
            (NumberDeviceClass::Duration, "duration"),
            (NumberDeviceClass::Energy, "energy"),
            (NumberDeviceClass::Humidity, "humidity"),
            (NumberDeviceClass::Illuminance, "illuminance"),
            (NumberDeviceClass::Power, "power"),
            (NumberDeviceClass::Temperature, "temperature"),
            (NumberDeviceClass::Voltage, "voltage"),
        ] {
            let def = Number::entity("n", "N").with_device_class(class).def;
            assert_eq!(def.device_class.as_deref(), Some(name));
        }
    }

    #[test]
    fn updates() {
        let attributes = |update: NumberUpdate| Value::Object(Number::attributes(update));
        assert_eq!(attributes(NumberUpdate::new()), json!({}));
        assert_eq!(
            attributes(NumberUpdate::new().state(NumberState::On).value(2.5)),
            json!({ "state": "ON", "value": 2.5 })
        );
        assert_eq!(
            attributes(
                NumberUpdate::new()
                    .state(NumberState::Unavailable)
                    .no_value()
            ),
            json!({ "state": "UNAVAILABLE", "value": null })
        );
        assert_eq!(
            attributes(NumberState::Unknown.into()),
            json!({ "state": "UNKNOWN" })
        );
    }

    #[test]
    fn commands() {
        let parse = |cmd_id, params: Value| Number::parse_command(cmd_id, map(params));
        assert_eq!(
            parse("set_value", json!({ "value": 2.5 })),
            Ok(NumberCommand::SetValue {
                value: 2.5,
                duration: None
            })
        );
        assert_eq!(
            parse("set_value", json!({ "value": 3, "duration": 500 })),
            Ok(NumberCommand::SetValue {
                value: 3.0,
                duration: Some(500)
            })
        );
        assert_eq!(
            parse("increment", json!({})),
            Ok(NumberCommand::Increment { step: None })
        );
        assert_eq!(
            parse("decrement", json!({ "step": 0.5 })),
            Ok(NumberCommand::Decrement { step: Some(0.5) })
        );
        for (cmd_id, params, error) in [
            ("set_value", json!({}), "missing parameter: value"),
            (
                "set_value",
                json!({ "value": "much" }),
                "invalid parameter: value",
            ),
            (
                "set_value",
                json!({ "value": 1, "duration": -5 }),
                "invalid parameter: duration",
            ),
            (
                "increment",
                json!({ "step": true }),
                "invalid parameter: step",
            ),
        ] {
            assert_eq!(
                parse(cmd_id, params),
                Err(CommandError::BadRequest(error.into()))
            );
        }
        assert!(matches!(
            parse("reset", json!({})),
            Err(CommandError::NotImplemented(_))
        ));
    }
}
