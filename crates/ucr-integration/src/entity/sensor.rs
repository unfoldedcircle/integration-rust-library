//! The sensor entity.

use serde_json::{Map, Value};

use super::{CommandError, Entity, EntityKind, STATE, UNAVAILABLE, UNKNOWN, rules, sealed};
use crate::Text;

/// A value a device measures or reports: a temperature, a battery level, a status text.
///
/// A sensor has no commands; add it with [`NoCommands`](super::NoCommands) as its handler.
///
/// ```
/// use ucr_integration::entity::{Sensor, SensorDeviceClass, SensorState, SensorUpdate};
///
/// let outside = Sensor::entity("sensor.outside", "Outside temperature")
///     .with_device_class(SensorDeviceClass::Temperature)
///     .with_decimals(1)
///     .with_attributes(SensorUpdate::new().state(SensorState::On).value(21.5));
/// ```
#[derive(Debug, Clone, Copy)]
pub struct Sensor;

impl Sensor {
    /// Defines a sensor entity.
    ///
    /// `id` identifies the entity in the driver and must not change, because the Remote stores
    /// it for every entity the user configured.
    pub fn entity(id: impl Into<String>, name: impl Into<Text>) -> Entity<Sensor> {
        Entity::new(uc_api::EntityType::Sensor.as_ref(), id, name)
    }
}

impl Entity<Sensor> {
    /// Sets what the sensor measures. It decides the default unit and how the Remote shows
    /// the value.
    #[must_use]
    pub fn with_device_class(mut self, class: SensorDeviceClass) -> Self {
        let class = match class {
            SensorDeviceClass::Custom => uc_api::SensorDeviceClass::Custom,
            SensorDeviceClass::Battery => uc_api::SensorDeviceClass::Battery,
            SensorDeviceClass::Current => uc_api::SensorDeviceClass::Current,
            SensorDeviceClass::Date => uc_api::SensorDeviceClass::Date,
            SensorDeviceClass::Duration => uc_api::SensorDeviceClass::Duration,
            SensorDeviceClass::Energy => uc_api::SensorDeviceClass::Energy,
            SensorDeviceClass::Humidity => uc_api::SensorDeviceClass::Humidity,
            SensorDeviceClass::Power => uc_api::SensorDeviceClass::Power,
            SensorDeviceClass::Temperature => uc_api::SensorDeviceClass::Temperature,
            SensorDeviceClass::Timestamp => uc_api::SensorDeviceClass::Timestamp,
            SensorDeviceClass::Voltage => uc_api::SensorDeviceClass::Voltage,
            SensorDeviceClass::Binary => uc_api::SensorDeviceClass::Binary,
        };
        self.def.device_class = Some(class.as_ref().to_owned());
        self
    }

    /// Sets the label of the value in a sensor widget on a page of the Remote. Without it, the
    /// widget shows the text the user gave it.
    #[must_use]
    pub fn with_custom_label(self, label: impl Into<String>) -> Self {
        self.option(uc_api::SensorOptionField::CustomLabel, label.into())
    }

    /// Sets the unit shown with the value, for a custom sensor or instead of the default unit
    /// of the device class.
    #[must_use]
    pub fn with_custom_unit(self, unit: impl Into<String>) -> Self {
        self.option(uc_api::SensorOptionField::CustomUnit, unit.into())
    }

    /// Sets the unit the sensor measures in, for example `°F`, so that the Remote can convert
    /// the value to the unit the user prefers. Applies to temperatures.
    #[must_use]
    pub fn with_native_unit(self, unit: impl Into<String>) -> Self {
        self.option(uc_api::SensorOptionField::NativeUnit, unit.into())
    }

    /// Sets how many decimal places the Remote shows of a numeric value, from 0 to 6.
    #[must_use]
    pub fn with_decimals(self, decimals: u8) -> Self {
        self.option(uc_api::SensorOptionField::Decimals, decimals)
    }

    fn option(mut self, option: uc_api::SensorOptionField, value: impl Into<Value>) -> Self {
        self.def
            .options
            .insert(option.as_ref().to_owned(), value.into());
        self
    }
}

/// What a sensor measures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum SensorDeviceClass {
    /// Anything, with a custom unit.
    Custom,
    /// A battery charge in percent.
    Battery,
    /// An electrical current in ampere.
    Current,
    /// A calendar date, as the text `YYYY-MM-DD`.
    Date,
    /// A time span, in seconds unless another unit is set.
    Duration,
    /// Energy in kilowatt-hours.
    Energy,
    /// Humidity in percent.
    Humidity,
    /// Power in watt.
    Power,
    /// A temperature, which the Remote converts to the unit the user prefers.
    Temperature,
    /// A point in time, as text in RFC 3339 format with the UTC offset.
    Timestamp,
    /// A voltage in volt.
    Voltage,
    /// On or off. The unit attribute names what it means.
    Binary,
}

/// The state of a sensor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum SensorState {
    /// The sensor provides values.
    On,
    /// The sensor cannot be reached. The Remote shows it as inactive.
    Unavailable,
    /// The sensor can be reached, but its state is not known.
    Unknown,
}

/// The value of a sensor: a number or a text.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum SensorValue {
    /// A measurement.
    Number(f64),
    /// A text, a date or a point in time.
    Text(String),
}

macro_rules! sensor_value_from_number {
    ($($number:ty),+) => {$(
        impl From<$number> for SensorValue {
            fn from(number: $number) -> Self {
                Self::Number(number.into())
            }
        }
    )+};
}
sensor_value_from_number!(f64, f32, i32, u32, i16, u16, i8, u8);

impl From<&str> for SensorValue {
    fn from(text: &str) -> Self {
        Self::Text(text.to_owned())
    }
}

impl From<String> for SensorValue {
    fn from(text: String) -> Self {
        Self::Text(text)
    }
}

/// A change of attributes of a sensor. Only what is set is reported.
///
/// ```
/// use ucr_integration::entity::{SensorState, SensorUpdate};
///
/// let measured = SensorUpdate::new().value(21.5);
/// let offline = SensorUpdate::new().state(SensorState::Unavailable).no_value();
/// ```
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SensorUpdate {
    state: Option<SensorState>,
    /// `Some(None)`: the sensor has no value.
    value: Option<Option<SensorValue>>,
    unit: Option<String>,
}

impl SensorUpdate {
    /// An update that changes nothing yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the state.
    #[must_use]
    pub fn state(mut self, state: SensorState) -> Self {
        self.state = Some(state);
        self
    }

    /// Sets the value: a number, or a text.
    #[must_use]
    pub fn value(mut self, value: impl Into<SensorValue>) -> Self {
        self.value = Some(Some(value.into()));
        self
    }

    /// Reports that the sensor has no value at the moment.
    #[must_use]
    pub fn no_value(mut self) -> Self {
        self.value = Some(None);
        self
    }

    /// Sets the unit of the value, if it is not the one of the entity.
    #[must_use]
    pub fn unit(mut self, unit: impl Into<String>) -> Self {
        self.unit = Some(unit.into());
        self
    }
}

impl From<SensorState> for SensorUpdate {
    fn from(state: SensorState) -> Self {
        Self::new().state(state)
    }
}

impl sealed::Sealed for Sensor {}

impl EntityKind for Sensor {
    /// A sensor has no commands.
    type Command = std::convert::Infallible;
    type Update = SensorUpdate;

    fn validate(_features: &[String], options: &Map<String, Value>) -> Result<(), String> {
        rules::integer_in(options, uc_api::SensorOptionField::Decimals.as_ref(), 0..=6)
    }

    fn parse_command(
        cmd_id: &str,
        _params: Map<String, Value>,
    ) -> Result<Self::Command, CommandError> {
        Err(CommandError::unknown_command(cmd_id))
    }

    fn attributes(update: Self::Update) -> Map<String, Value> {
        let mut attributes = Map::new();
        if let Some(state) = update.state {
            let state = match state {
                SensorState::On => "ON",
                SensorState::Unavailable => UNAVAILABLE,
                SensorState::Unknown => UNKNOWN,
            };
            attributes.insert(STATE.to_owned(), state.into());
        }
        if let Some(value) = update.value {
            let attribute = uc_api::SensorAttribute::Value.as_ref();
            let value = match value {
                Some(SensorValue::Number(number)) => rules::attribute_number(attribute, number),
                Some(SensorValue::Text(text)) => Some(text.into()),
                None => Some(Value::Null),
            };
            if let Some(value) = value {
                attributes.insert(attribute.to_owned(), value);
            }
        }
        if let Some(unit) = update.unit {
            let attribute = uc_api::SensorAttribute::Unit.as_ref();
            attributes.insert(attribute.to_owned(), unit.into());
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
        let entity = Sensor::entity("sensor-1", "Sensor");
        assert_eq!(
            serde_json::to_value(&entity.def).unwrap(),
            json!({
                "entity_id": "sensor-1",
                "entity_type": "sensor",
                "name": { "en": "Sensor" },
                "features": []
            })
        );
        let entity = Sensor::entity("sensor-1", "Sensor")
            .with_device_class(SensorDeviceClass::Temperature)
            .with_custom_label("Outside")
            .with_custom_unit("K")
            .with_native_unit("°F")
            .with_decimals(1);
        let def = serde_json::to_value(&entity.def).unwrap();
        assert_eq!(def["device_class"], "temperature");
        assert_eq!(
            def["options"],
            json!({ "custom_label": "Outside", "custom_unit": "K", "native_unit": "°F", "decimals": 1 })
        );

        let classes = [
            (SensorDeviceClass::Custom, "custom"),
            (SensorDeviceClass::Battery, "battery"),
            (SensorDeviceClass::Current, "current"),
            (SensorDeviceClass::Date, "date"),
            (SensorDeviceClass::Duration, "duration"),
            (SensorDeviceClass::Energy, "energy"),
            (SensorDeviceClass::Humidity, "humidity"),
            (SensorDeviceClass::Power, "power"),
            (SensorDeviceClass::Timestamp, "timestamp"),
            (SensorDeviceClass::Voltage, "voltage"),
            (SensorDeviceClass::Binary, "binary"),
        ];
        for (class, name) in classes {
            let def = Sensor::entity("s", "S").with_device_class(class).def;
            assert_eq!(def.device_class.as_deref(), Some(name));
        }
    }

    #[test]
    fn updates() {
        let attributes = |update: SensorUpdate| Value::Object(Sensor::attributes(update));
        assert_eq!(attributes(SensorUpdate::new()), json!({}));
        assert_eq!(
            attributes(SensorUpdate::new().value(21.5)),
            json!({ "value": 21.5 })
        );
        assert_eq!(
            attributes(SensorUpdate::new().value(3)),
            json!({ "value": 3.0 })
        );
        assert_eq!(
            attributes(SensorUpdate::new().value("2026-11-15").unit("date")),
            json!({ "value": "2026-11-15", "unit": "date" })
        );
        assert_eq!(
            attributes(
                SensorUpdate::new()
                    .state(SensorState::Unavailable)
                    .no_value()
            ),
            json!({ "state": "UNAVAILABLE", "value": null })
        );
        assert_eq!(attributes(SensorState::On.into()), json!({ "state": "ON" }));
        assert_eq!(
            attributes(SensorState::Unknown.into()),
            json!({ "state": "UNKNOWN" })
        );
    }

    #[test]
    fn a_sensor_has_no_commands() {
        assert_eq!(
            Sensor::parse_command("on", Map::new()),
            Err(CommandError::NotImplemented("unknown command: on".into()))
        );
    }
}
