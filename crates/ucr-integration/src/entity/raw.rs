//! Entities of a type the library has no kind for.

use serde_json::{Map, Value};

use super::{CommandError, Entity, EntityKind, sealed};
use crate::Text;

/// An entity of any type, with features, attributes and commands as they are on the wire.
///
/// Use it for an entity type the library has no kind for yet. The names and values are the ones
/// of the [entity documentation](https://github.com/unfoldedcircle/core-api/tree/main/doc/entities);
/// the library does not check them.
///
/// ```
/// use ucr_integration::entity::{Raw, RawUpdate};
///
/// let sensor = Raw::entity("sensor", "sensor.outside", "Outside temperature")
///     .with_device_class("temperature")
///     .with_option("decimals", 1)
///     .with_attributes(RawUpdate::new().set("state", "ON").set("value", 21.5));
/// ```
#[derive(Debug, Clone, Copy)]
pub struct Raw;

impl Raw {
    /// Defines an entity of the given type, for example `sensor` or `ir_emitter`.
    ///
    /// `id` identifies the entity in the driver and must not change, because the Remote stores
    /// it for every entity the user configured.
    pub fn entity(
        entity_type: impl AsRef<str>,
        id: impl Into<String>,
        name: impl Into<Text>,
    ) -> Entity<Raw> {
        Entity::new(entity_type.as_ref(), id, name)
    }
}

impl Entity<Raw> {
    /// Sets the features of the entity, replacing the ones set before.
    #[must_use]
    pub fn with_features<S: Into<String>>(mut self, features: impl IntoIterator<Item = S>) -> Self {
        self.def.features = features.into_iter().map(Into::into).collect();
        self
    }

    /// Sets the device class of the entity.
    #[must_use]
    pub fn with_device_class(mut self, class: impl Into<String>) -> Self {
        self.def.device_class = Some(class.into());
        self
    }

    /// Sets an option of the entity.
    #[must_use]
    pub fn with_option(mut self, name: impl Into<String>, value: impl Into<Value>) -> Self {
        self.def.options.insert(name.into(), value.into());
        self
    }
}

/// A change of attributes of a [`Raw`] entity, by attribute name.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RawUpdate {
    attributes: Map<String, Value>,
}

impl RawUpdate {
    /// An update that changes nothing yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets an attribute.
    #[must_use]
    pub fn set(mut self, attribute: impl Into<String>, value: impl Into<Value>) -> Self {
        self.attributes.insert(attribute.into(), value.into());
        self
    }
}

/// A command for a [`Raw`] entity, as the Remote sent it.
#[derive(Debug, Clone, PartialEq)]
pub struct RawCommand {
    /// The id of the command, for example `on`.
    pub cmd_id: String,
    /// The parameters of the command. Empty if it has none.
    pub params: Map<String, Value>,
}

impl sealed::Sealed for Raw {}

impl EntityKind for Raw {
    type Command = RawCommand;
    type Update = RawUpdate;

    fn parse_command(
        cmd_id: &str,
        params: Map<String, Value>,
    ) -> Result<Self::Command, CommandError> {
        Ok(RawCommand {
            cmd_id: cmd_id.to_owned(),
            params,
        })
    }

    fn attributes(update: Self::Update) -> Map<String, Value> {
        update.attributes
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn definition() {
        let entity = Raw::entity("ir_emitter", "ir-1", "IR emitter")
            .with_features(["send_ir"])
            .with_device_class("some_class")
            .with_option("ports", json!([{ "port_id": "1", "name": "Front" }]));
        assert_eq!(
            serde_json::to_value(&entity.def).unwrap(),
            json!({
                "entity_id": "ir-1",
                "entity_type": "ir_emitter",
                "device_class": "some_class",
                "name": { "en": "IR emitter" },
                "features": ["send_ir"],
                "options": { "ports": [{ "port_id": "1", "name": "Front" }] }
            })
        );
    }

    #[test]
    fn updates_and_commands_are_passed_on() {
        let update = RawUpdate::new().set("state", "ON").set("value", 3);
        assert_eq!(
            Value::Object(Raw::attributes(update)),
            json!({ "state": "ON", "value": 3 })
        );

        let params = json!({ "code": "3;0x20DF10EF;32;0" });
        let command = Raw::parse_command("send_ir", params.as_object().unwrap().clone());
        assert_eq!(
            command,
            Ok(RawCommand {
                cmd_id: "send_ir".into(),
                params: params.as_object().unwrap().clone(),
            })
        );
    }
}
