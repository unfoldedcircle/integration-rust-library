//! The messages the driver sends.

use std::collections::HashMap;

use serde_json::{Value, json};
use uc_api::intg::ws::{
    DeviceStateMsgData, DriverEvent, DriverRequest, DriverResponse, DriverVersionMsgData,
};
use uc_api::intg::{AssistantEvent, DriverSetupChange, IntegrationVersion};
use uc_api::model::intg::{
    IntegrationSetupError, IntegrationSetupState, RequireUserAction, SetupChangeEventType,
};
use uc_api::ws::{EventCategory, WsMessage, WsResponse, WsResultMsgData};

use super::entity::{EntityDef, EntityRemoved, EntityState};
use crate::media::MediaAnswer;
use crate::{DeviceState, DriverMetadata, INTEGRATION_API_VERSION};

// Not part of the `uc_api` name enums.
const AUTHENTICATION: &str = "authentication";
const AUTH_REQUIRED: &str = "auth_required";

/// The driver's name and versions, sent with several messages.
fn version_data(metadata: &DriverMetadata) -> Value {
    json!(DriverVersionMsgData {
        // A plain string: the English name, or else the name in another language.
        name: metadata.name().any().map(str::to_owned),
        version: Some(IntegrationVersion {
            api: Some(INTEGRATION_API_VERSION.to_owned()),
            driver: Some(metadata.version().to_owned()),
        }),
    })
}

fn event(name: &str, cat: Option<EventCategory>, data: Value) -> WsMessage {
    WsMessage {
        kind: Some("event".into()),
        msg: Some(name.into()),
        cat,
        msg_data: Some(data),
        ..WsMessage::default()
    }
}

/// The event that asks a Remote to authenticate with an `auth` request.
pub(crate) fn auth_required(metadata: &DriverMetadata) -> WsMessage {
    event(AUTH_REQUIRED, None, version_data(metadata))
}

/// A successful authentication. `req_id` is 0 if the Remote did not ask.
pub(crate) fn authenticated(req_id: u32, metadata: &DriverMetadata) -> WsMessage {
    WsMessage::response_json(req_id, AUTHENTICATION, version_data(metadata))
}

/// A failed authentication.
pub(crate) fn authentication_failed(req_id: u32) -> WsMessage {
    WsMessage {
        kind: Some("resp".into()),
        req_id: Some(req_id),
        msg: Some(AUTHENTICATION.into()),
        code: Some(401),
        ..WsMessage::default()
    }
}

/// An error response to a request.
pub(crate) fn error(req_id: u32, status: u16, code: &str, message: &str) -> WsMessage {
    WsResponse::error(req_id, status, WsResultMsgData::new(code, message)).into()
}

pub(crate) fn driver_version(req_id: u32, metadata: &DriverMetadata) -> WsMessage {
    WsMessage::response_json(
        req_id,
        DriverResponse::DriverVersion.as_ref(),
        version_data(metadata),
    )
}

pub(crate) fn driver_metadata(req_id: u32, metadata: &DriverMetadata) -> WsMessage {
    WsMessage::response(req_id, DriverResponse::DriverMetadata.as_ref(), metadata)
}

pub(crate) fn device_state(state: DeviceState) -> WsMessage {
    event(
        DriverEvent::DeviceState.as_ref(),
        Some(EventCategory::Device),
        json!(DeviceStateMsgData {
            device_id: None,
            state: state.wire(),
        }),
    )
}

/// The response to a request that succeeded and returns nothing.
pub(crate) fn ok(req_id: u32) -> WsMessage {
    WsResponse::result(req_id, 200).into()
}

pub(crate) fn available_entities<'a>(
    req_id: u32,
    filter: Option<&Value>,
    entities: impl Iterator<Item = &'a EntityDef>,
) -> WsMessage {
    let mut data = json!({ "available_entities": entities.collect::<Vec<_>>() });
    if let Some(filter) = filter {
        data["filter"] = filter.clone();
    }
    WsMessage::response_json(req_id, DriverResponse::AvailableEntities.as_ref(), data)
}

pub(crate) fn entity_states(req_id: u32, states: &[EntityState<'_>]) -> WsMessage {
    WsMessage::response(req_id, DriverResponse::EntityStates.as_ref(), states)
}

pub(crate) fn entity_change(state: &EntityState<'_>) -> WsMessage {
    entity_event(DriverEvent::EntityChange, json!(state))
}

pub(crate) fn entity_available(def: &EntityDef) -> WsMessage {
    entity_event(DriverEvent::EntityAvailable, json!(def))
}

pub(crate) fn entity_removed(entity_type: &str, entity_id: &str) -> WsMessage {
    let removed = EntityRemoved {
        entity_type,
        entity_id,
    };
    entity_event(DriverEvent::EntityRemoved, json!(removed))
}

fn entity_event(name: DriverEvent, data: Value) -> WsMessage {
    event(name.as_ref(), Some(EventCategory::Entity), data)
}

/// The event that shows the user that the setup is still working.
pub(crate) fn setup_progress() -> WsMessage {
    setup_change(DriverSetupChange {
        event_type: SetupChangeEventType::Setup,
        state: IntegrationSetupState::Setup,
        error: None,
        error_message: None,
        require_user_action: None,
    })
}

/// The event that shows the user a page. `invalid`: what was wrong with the last input.
pub(crate) fn setup_page(
    page: RequireUserAction,
    invalid: Option<HashMap<String, String>>,
) -> WsMessage {
    setup_change(DriverSetupChange {
        event_type: SetupChangeEventType::Setup,
        state: IntegrationSetupState::WaitUserAction,
        error: invalid
            .is_some()
            .then_some(IntegrationSetupError::InvalidInput),
        error_message: invalid,
        require_user_action: Some(page),
    })
}

/// The event that ends a setup, successfully or with an error and its message.
pub(crate) fn setup_stop(
    error: Option<(IntegrationSetupError, Option<HashMap<String, String>>)>,
) -> WsMessage {
    let state = match error {
        Some(_) => IntegrationSetupState::Error,
        None => IntegrationSetupState::Ok,
    };
    let (error, error_message) = error.unzip();
    setup_change(DriverSetupChange {
        event_type: SetupChangeEventType::Stop,
        state,
        error,
        error_message: error_message.flatten(),
        require_user_action: None,
    })
}

fn setup_change(change: DriverSetupChange) -> WsMessage {
    event(
        DriverEvent::DriverSetupChange.as_ref(),
        Some(EventCategory::Device),
        json!(change),
    )
}

/// The response to a browse or search request.
pub(crate) fn media(req_id: u32, answer: MediaAnswer) -> WsMessage {
    let (name, data) = match answer {
        MediaAnswer::Browse(data) => (DriverResponse::MediaBrowse, data),
        MediaAnswer::Search(data) => (DriverResponse::MediaSearch, data),
    };
    WsMessage::response_json(req_id, name.as_ref(), data)
}

/// An event of a voice session.
pub(crate) fn assistant_event(assistant_event: &AssistantEvent) -> WsMessage {
    entity_event(DriverEvent::AssistantEvent, json!(assistant_event))
}

/// A request to the Remote that has no data.
pub(crate) fn request(id: u32, request: DriverRequest) -> WsMessage {
    WsMessage::simple_request(id, request.as_ref())
}

/// The text of a message as it is sent.
pub(crate) fn to_text(message: &WsMessage) -> String {
    // A `WsMessage` holds only JSON values and string keys, which always serialize.
    serde_json::to_string(message).expect("a message serializes to JSON")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn metadata() -> DriverMetadata {
        DriverMetadata::new("my-integration", "My integration", "1.0.0").unwrap()
    }

    fn value(message: &WsMessage) -> Value {
        serde_json::from_str(&to_text(message)).unwrap()
    }

    fn version() -> Value {
        json!({
            "name": "My integration",
            "version": { "api": INTEGRATION_API_VERSION, "driver": "1.0.0" }
        })
    }

    #[test]
    fn auth_required_event() {
        assert_eq!(
            value(&auth_required(&metadata())),
            json!({ "kind": "event", "msg": "auth_required", "msg_data": version() })
        );
    }

    #[test]
    fn authentication_responses() {
        assert_eq!(
            value(&authenticated(0, &metadata())),
            json!({ "kind": "resp", "req_id": 0, "msg": "authentication", "code": 200, "msg_data": version() })
        );
        assert_eq!(
            value(&authentication_failed(1)),
            json!({ "kind": "resp", "req_id": 1, "msg": "authentication", "code": 401 })
        );
    }

    #[test]
    fn error_result() {
        assert_eq!(
            value(&error(124, 400, "BAD_REQUEST", "missing field: msg")),
            json!({
                "kind": "resp",
                "req_id": 124,
                "msg": "result",
                "code": 400,
                "msg_data": { "code": "BAD_REQUEST", "message": "missing field: msg" }
            })
        );
    }

    #[test]
    fn driver_version_response() {
        assert_eq!(
            value(&driver_version(5, &metadata())),
            json!({ "kind": "resp", "req_id": 5, "msg": "driver_version", "code": 200, "msg_data": version() })
        );
    }

    #[test]
    fn driver_metadata_response() {
        assert_eq!(
            value(&driver_metadata(6, &metadata().with_port(9080))),
            json!({
                "kind": "resp",
                "req_id": 6,
                "msg": "driver_metadata",
                "code": 200,
                "msg_data": {
                    "driver_id": "my-integration",
                    "name": { "en": "My integration" },
                    "version": "1.0.0"
                }
            })
        );
    }

    #[test]
    fn device_state_event() {
        assert_eq!(
            value(&device_state(DeviceState::Connected)),
            json!({
                "kind": "event",
                "msg": "device_state",
                "cat": "DEVICE",
                "msg_data": { "state": "CONNECTED" }
            })
        );
    }

    #[test]
    fn ok_result() {
        assert_eq!(
            value(&ok(123)),
            json!({ "kind": "resp", "req_id": 123, "msg": "result", "code": 200 })
        );
    }

    fn switch() -> EntityDef {
        EntityDef {
            entity_id: "switch-1".into(),
            entity_type: "switch".into(),
            device_class: Some("outlet".into()),
            name: crate::Text::en("Switch"),
            icon: None,
            description: None,
            features: vec!["on_off".into()],
            area: None,
            options: serde_json::Map::new(),
        }
    }

    fn switch_json() -> Value {
        json!({
            "entity_id": "switch-1",
            "entity_type": "switch",
            "device_class": "outlet",
            "name": { "en": "Switch" },
            "features": ["on_off"]
        })
    }

    #[test]
    fn available_entities_response() {
        let entities = [switch()];
        assert_eq!(
            value(&available_entities(4, None, entities.iter())),
            json!({
                "kind": "resp", "req_id": 4, "msg": "available_entities", "code": 200,
                "msg_data": { "available_entities": [switch_json()] }
            })
        );
        let filter = json!({ "entity_type": "button" });
        assert_eq!(
            value(&available_entities(4, Some(&filter), [].iter()))["msg_data"],
            json!({ "filter": { "entity_type": "button" }, "available_entities": [] })
        );
    }

    #[test]
    fn entity_state_messages() {
        let attributes = json!({ "state": "ON" });
        let state = EntityState {
            entity_type: "switch",
            entity_id: "switch-1",
            attributes: attributes.as_object().unwrap(),
        };
        let state_json = json!({
            "entity_type": "switch", "entity_id": "switch-1", "attributes": { "state": "ON" }
        });
        assert_eq!(
            value(&entity_change(&state)),
            json!({ "kind": "event", "msg": "entity_change", "cat": "ENTITY", "msg_data": state_json })
        );
        assert_eq!(
            value(&entity_states(9, &[state])),
            json!({ "kind": "resp", "req_id": 9, "msg": "entity_states", "code": 200, "msg_data": [state_json] })
        );
    }

    #[test]
    fn entity_available_and_removed_events() {
        assert_eq!(
            value(&entity_available(&switch())),
            json!({ "kind": "event", "msg": "entity_available", "cat": "ENTITY", "msg_data": switch_json() })
        );
        assert_eq!(
            value(&entity_removed("switch", "switch-1")),
            json!({
                "kind": "event", "msg": "entity_removed", "cat": "ENTITY",
                "msg_data": { "entity_type": "switch", "entity_id": "switch-1" }
            })
        );
    }

    #[test]
    fn setup_events() {
        let event = |data: Value| json!({ "kind": "event", "msg": "driver_setup_change", "cat": "DEVICE", "msg_data": data });
        assert_eq!(
            value(&setup_progress()),
            event(json!({ "event_type": "SETUP", "state": "SETUP" }))
        );
        assert_eq!(
            value(&setup_stop(None)),
            event(json!({ "event_type": "STOP", "state": "OK" }))
        );
        let message = HashMap::from([("en".to_owned(), "No bridge found".to_owned())]);
        assert_eq!(
            value(&setup_stop(Some((
                IntegrationSetupError::NotFound,
                Some(message.clone())
            )))),
            event(json!({
                "event_type": "STOP", "state": "ERROR", "error": "NOT_FOUND",
                "error_message": { "en": "No bridge found" }
            }))
        );
        assert_eq!(
            value(&setup_stop(Some((IntegrationSetupError::Other, None)))),
            event(json!({ "event_type": "STOP", "state": "ERROR", "error": "OTHER" }))
        );

        let form = || {
            let form = crate::setup::Form::new("Pairing");
            RequireUserAction::Input(form.to_wire())
        };
        let page = json!({ "input": { "title": { "en": "Pairing" }, "settings": [] } });
        assert_eq!(
            value(&setup_page(form(), None)),
            event(json!({
                "event_type": "SETUP", "state": "WAIT_USER_ACTION", "require_user_action": page
            }))
        );
        assert_eq!(
            value(&setup_page(form(), Some(message))),
            event(json!({
                "event_type": "SETUP", "state": "WAIT_USER_ACTION", "error": "INVALID_INPUT",
                "error_message": { "en": "No bridge found" }, "require_user_action": page
            }))
        );
        let confirmation = crate::setup::Confirmation::new("Sure?").to_wire();
        assert_eq!(
            value(&setup_page(
                RequireUserAction::Confirmation(confirmation),
                None
            ))["msg_data"]["require_user_action"],
            json!({ "confirmation": { "title": { "en": "Sure?" } } })
        );
    }

    #[test]
    fn media_responses() {
        let data = json!({ "media": { "media_id": "root", "title": "Library" } });
        assert_eq!(
            value(&media(4, MediaAnswer::Browse(data.clone()))),
            json!({ "kind": "resp", "req_id": 4, "msg": "media_browse", "code": 200, "msg_data": data })
        );
        let data = json!({ "media": [] });
        assert_eq!(
            value(&media(5, MediaAnswer::Search(data.clone()))),
            json!({ "kind": "resp", "req_id": 5, "msg": "media_search", "code": 200, "msg_data": data })
        );
    }

    #[test]
    fn assistant_events() {
        use uc_api::intg::{AssistantError, AssistantErrorCode, AssistantSttResponse};

        let (entity_id, session_id) = ("va-1".to_owned(), 8);
        let ready = AssistantEvent::Ready {
            entity_id: entity_id.clone(),
            session_id,
        };
        assert_eq!(
            value(&assistant_event(&ready)),
            json!({
                "kind": "event", "msg": "assistant_event", "cat": "ENTITY",
                "msg_data": { "type": "ready", "entity_id": "va-1", "session_id": 8 }
            })
        );
        let transcript = AssistantEvent::SttResponse {
            entity_id: entity_id.clone(),
            session_id,
            data: AssistantSttResponse::new("turn on the light"),
        };
        assert_eq!(
            value(&assistant_event(&transcript))["msg_data"],
            json!({
                "type": "stt_response", "entity_id": "va-1", "session_id": 8,
                "data": { "text": "turn on the light" }
            })
        );
        let error = AssistantEvent::Error {
            entity_id,
            session_id,
            data: AssistantError::new(AssistantErrorCode::InvalidAudio, "bad"),
        };
        assert_eq!(
            value(&assistant_event(&error))["msg_data"]["data"],
            json!({ "code": "INVALID_AUDIO", "message": "bad" })
        );
    }

    #[test]
    fn requests_to_the_remote() {
        assert_eq!(
            value(&request(1, DriverRequest::GetVersion)),
            json!({ "kind": "req", "id": 1, "msg": "get_version" })
        );
        assert_eq!(
            value(&request(2, DriverRequest::GetSupportedEntityTypes)),
            json!({ "kind": "req", "id": 2, "msg": "get_supported_entity_types" })
        );
        assert_eq!(
            value(&request(3, DriverRequest::GetLocalizationCfg)),
            json!({ "kind": "req", "id": 3, "msg": "get_localization_cfg" })
        );
    }
}
