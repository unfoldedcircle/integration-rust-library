//! The entity messages and the setup answers on the wire.
//!
//! `uc_api` has types for them, but with a closed enum for the entity type, and a setup answer
//! type that rejects any other field: a message of a newer Remote could not be read.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::Text;

/// The definition of an entity as a Remote receives it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct EntityDef {
    pub(crate) entity_id: String,
    pub(crate) entity_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) device_class: Option<String>,
    pub(crate) name: Text,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) icon: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) description: Option<Text>,
    pub(crate) features: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) area: Option<String>,
    #[serde(skip_serializing_if = "Map::is_empty")]
    pub(crate) options: Map<String, Value>,
}

/// The data of `entity_change`, and of one item of `entity_states`.
#[derive(Debug, Serialize)]
pub(crate) struct EntityState<'a> {
    pub(crate) entity_type: &'a str,
    pub(crate) entity_id: &'a str,
    pub(crate) attributes: &'a Map<String, Value>,
}

/// The data of `entity_removed`.
#[derive(Debug, Serialize)]
pub(crate) struct EntityRemoved<'a> {
    pub(crate) entity_type: &'a str,
    pub(crate) entity_id: &'a str,
}

/// The data of `entity_command`. The entity type a Remote sends with it is not needed.
#[derive(Debug, Deserialize)]
pub(crate) struct EntityCommand {
    pub(crate) entity_id: String,
    pub(crate) cmd_id: String,
    #[serde(default)]
    pub(crate) params: Option<Map<String, Value>>,
}

/// The data of `subscribe_events` and `unsubscribe_events`.
#[derive(Debug, Default, Deserialize)]
pub(crate) struct EntityIds {
    /// Missing or `null`: no ids, which the requests take as all entities.
    #[serde(default, deserialize_with = "null_is_empty")]
    pub(crate) entity_ids: Vec<String>,
}

fn null_is_empty<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<String>, D::Error> {
    Option::<Vec<String>>::deserialize(deserializer).map(Option::unwrap_or_default)
}

/// The data of `set_driver_user_data`: input values or a confirmation. Other fields are
/// ignored, so that a newer Remote that adds one can still answer a setup page.
#[derive(Debug, Default, Deserialize)]
pub(crate) struct SetupUserData {
    pub(crate) input_values: Option<HashMap<String, String>>,
    pub(crate) confirm: Option<bool>,
}

/// The data of `get_available_entities`.
#[derive(Debug, Default, Deserialize)]
pub(crate) struct AvailableEntities {
    #[serde(default)]
    pub(crate) filter: Option<Value>,
}

impl AvailableEntities {
    /// The entity type the request is limited to.
    pub(crate) fn entity_type(&self) -> Option<&str> {
        self.filter.as_ref()?.get("entity_type")?.as_str()
    }
}

/// Reads the data of a request. Missing data is read as an empty object, so that a request
/// whose fields are all optional may omit it.
pub(crate) fn data<T: serde::de::DeserializeOwned>(data: Option<&Value>) -> Option<T> {
    match data {
        Some(data) => T::deserialize(data).ok(),
        None => T::deserialize(Value::Object(Map::new())).ok(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_definition_omits_what_is_not_set() {
        let def = EntityDef {
            entity_id: "switch-1".into(),
            entity_type: "switch".into(),
            device_class: None,
            name: Text::en("Switch"),
            icon: None,
            description: None,
            features: vec!["on_off".into()],
            area: None,
            options: Map::new(),
        };
        assert_eq!(
            serde_json::to_value(&def).unwrap(),
            json!({
                "entity_id": "switch-1",
                "entity_type": "switch",
                "name": { "en": "Switch" },
                "features": ["on_off"]
            })
        );
    }

    #[test]
    fn a_command_needs_only_the_entity_and_the_command() {
        let command: EntityCommand = data(Some(&json!({
            "entity_type": "a_type_of_the_future",
            "entity_id": "light-1",
            "cmd_id": "on",
            "params": { "brightness": 50 }
        })))
        .unwrap();
        assert_eq!(command.entity_id, "light-1");
        assert_eq!(command.cmd_id, "on");
        assert_eq!(command.params.unwrap()["brightness"], 50);

        let command: EntityCommand =
            data(Some(&json!({ "entity_id": "button-1", "cmd_id": "push" }))).unwrap();
        assert!(command.params.is_none());

        assert!(data::<EntityCommand>(Some(&json!({ "cmd_id": "push" }))).is_none());
        assert!(data::<EntityCommand>(Some(&json!({ "entity_id": "button-1" }))).is_none());
        assert!(data::<EntityCommand>(None).is_none());
    }

    #[test]
    fn entity_ids_and_filter_are_optional() {
        assert!(data::<EntityIds>(None).unwrap().entity_ids.is_empty());
        assert!(
            data::<EntityIds>(Some(&json!({})))
                .unwrap()
                .entity_ids
                .is_empty()
        );
        let ids: EntityIds = data(Some(&json!({ "entity_ids": ["a", "b"] }))).unwrap();
        assert_eq!(ids.entity_ids, ["a", "b"]);
        assert!(data::<EntityIds>(Some(&json!({ "entity_ids": "a" }))).is_none());

        assert_eq!(data::<AvailableEntities>(None).unwrap().entity_type(), None);
        let request: AvailableEntities =
            data(Some(&json!({ "filter": { "entity_type": "button" } }))).unwrap();
        assert_eq!(request.entity_type(), Some("button"));
    }
}
