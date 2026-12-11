//! The messages the driver sends.

use serde_json::{Value, json};
use uc_api::intg::IntegrationVersion;
use uc_api::intg::ws::{
    DeviceStateMsgData, DriverEvent, DriverRequest, DriverResponse, DriverVersionMsgData,
};
use uc_api::ws::{EventCategory, WsMessage, WsResponse, WsResultMsgData};

use crate::{DeviceState, DriverMetadata, INTEGRATION_API_VERSION};

// Not part of the `uc_api` name enums.
const AUTHENTICATION: &str = "authentication";
const AUTH_REQUIRED: &str = "auth_required";

/// The driver's name and versions, sent with several messages.
fn version_data(metadata: &DriverMetadata) -> Value {
    json!(DriverVersionMsgData {
        name: Some(metadata.driver_id().to_owned()),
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
            "name": "my-integration",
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
