//! The state of the driver and how it reacts to what Remotes and the driver do. No I/O.

use std::collections::{BTreeMap, HashMap};
use std::str::FromStr;
use std::sync::Arc;

use serde_json::Value;
use tracing::{debug, info};
use uc_api::intg::ws::{DriverRequest, R2Event, R2Request};
use uc_api::ws::WsMessage;

use crate::auth::token_matches;
use crate::protocol::{Incoming, ParseError, outgoing};
use crate::{DeviceState, DriverMetadata};

/// Identifies a connection for as long as the driver runs.
pub(crate) type ConnId = u64;

/// WebSocket close code "policy violation".
pub(crate) const CLOSE_POLICY: u16 = 1008;
/// This many malformed messages in a row end a connection.
const MAX_MALFORMED: u8 = 10;
// The message name of the authentication request; not part of the `uc_api` name enums.
const AUTH: &str = "auth";

/// Something that happened.
#[derive(Debug)]
pub(crate) enum Input {
    /// A Remote connected. `header_auth`: it sent the right token in the connection request.
    Connected { conn: ConnId, header_auth: bool },
    /// A Remote sent a well-formed message.
    Message { conn: ConnId, message: Incoming },
    /// A Remote sent a malformed message.
    Invalid { conn: ConnId, error: ParseError },
    /// The connection of a Remote ended.
    Disconnected { conn: ConnId },
    /// The time a Remote has to authenticate is over.
    AuthTimeout { conn: ConnId },
    /// The driver set its device state.
    SetDeviceState(DeviceState),
}

/// Something to do.
#[derive(Debug)]
pub(crate) enum Effect {
    /// Send a message to a Remote.
    Send { conn: ConnId, message: WsMessage },
    /// Close the connection of a Remote, after the messages sent before.
    Close { conn: ConnId, code: u16 },
    /// Report [`Input::AuthTimeout`] for the connection when the time to authenticate is over.
    StartAuthTimer { conn: ConnId },
}

/// What a Remote reported about itself.
#[derive(Debug, Default, PartialEq)]
// Read by the changes that add entities (supported entity types) and setup (language).
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) struct RemoteInfo {
    pub(crate) api_version: Option<String>,
    pub(crate) supported_entity_types: Option<Vec<String>>,
    pub(crate) language: Option<String>,
}

#[derive(Debug)]
struct Session {
    authenticated: bool,
    standby: bool,
    /// Malformed messages in a row.
    malformed: u8,
    last_request_id: u32,
    /// Requests to the Remote that are not answered yet.
    pending: HashMap<u32, DriverRequest>,
    remote: RemoteInfo,
}

impl Session {
    fn new() -> Self {
        Self {
            authenticated: false,
            standby: false,
            malformed: 0,
            last_request_id: 0,
            pending: HashMap::new(),
            remote: RemoteInfo::default(),
        }
    }

    /// Whether events may be sent to the Remote.
    fn receives_events(&self) -> bool {
        self.authenticated && !self.standby
    }
}

/// The state of the driver.
pub(crate) struct Core {
    metadata: Arc<DriverMetadata>,
    token: Option<String>,
    device_state: DeviceState,
    // Ordered, so that effects for several Remotes come in a defined order.
    sessions: BTreeMap<ConnId, Session>,
}

impl Core {
    pub(crate) fn new(metadata: Arc<DriverMetadata>, token: Option<String>) -> Self {
        Self {
            metadata,
            token,
            device_state: DeviceState::Disconnected,
            sessions: BTreeMap::new(),
        }
    }

    /// Reacts to an input. The effects are to be applied in order.
    pub(crate) fn handle(&mut self, input: Input) -> Vec<Effect> {
        let mut effects = Vec::new();
        match input {
            Input::Connected { conn, header_auth } => {
                self.sessions.insert(conn, Session::new());
                if self.token.is_none() || header_auth {
                    self.authenticated(conn, 0, &mut effects);
                } else {
                    let message = outgoing::auth_required(&self.metadata);
                    effects.push(Effect::Send { conn, message });
                    effects.push(Effect::StartAuthTimer { conn });
                }
            }
            Input::Message { conn, message } => {
                let Some(session) = self.sessions.get_mut(&conn) else {
                    return effects;
                };
                session.malformed = 0;
                match message {
                    Incoming::Request { id, msg, data } => {
                        self.request(conn, id, &msg, data.as_ref(), &mut effects);
                    }
                    Incoming::Response { req_id, data, .. } => self.response(conn, req_id, data),
                    Incoming::Event { msg, .. } => self.event(conn, &msg, &mut effects),
                }
            }
            Input::Invalid { conn, error } => {
                let Some(session) = self.sessions.get_mut(&conn) else {
                    return effects;
                };
                session.malformed += 1;
                debug!(conn, reason = error.reason, "malformed message");
                let message =
                    outgoing::error(error.id.unwrap_or(0), 400, "BAD_REQUEST", error.reason);
                effects.push(Effect::Send { conn, message });
                if session.malformed >= MAX_MALFORMED {
                    info!(conn, "closing: too many malformed messages");
                    effects.push(Effect::Close {
                        conn,
                        code: CLOSE_POLICY,
                    });
                }
            }
            Input::Disconnected { conn } => {
                self.sessions.remove(&conn);
            }
            Input::AuthTimeout { conn } => {
                if self.sessions.get(&conn).is_some_and(|s| !s.authenticated) {
                    info!(conn, "closing: not authenticated in time");
                    effects.push(Effect::Close {
                        conn,
                        code: CLOSE_POLICY,
                    });
                }
            }
            Input::SetDeviceState(state) => {
                if state != self.device_state {
                    self.device_state = state;
                    for (&conn, session) in &self.sessions {
                        if session.receives_events() {
                            let message = outgoing::device_state(state);
                            effects.push(Effect::Send { conn, message });
                        }
                    }
                }
            }
        }
        effects
    }

    /// Marks the session as authenticated, tells the Remote and asks what it supports.
    fn authenticated(&mut self, conn: ConnId, req_id: u32, effects: &mut Vec<Effect>) {
        let Some(session) = self.sessions.get_mut(&conn) else {
            return;
        };
        session.authenticated = true;
        let message = outgoing::authenticated(req_id, &self.metadata);
        effects.push(Effect::Send { conn, message });

        for request in [
            DriverRequest::GetVersion,
            DriverRequest::GetSupportedEntityTypes,
            DriverRequest::GetLocalizationCfg,
        ] {
            session.last_request_id += 1;
            let id = session.last_request_id;
            session.pending.insert(id, request);
            let message = outgoing::request(id, request);
            effects.push(Effect::Send { conn, message });
        }
    }

    fn request(
        &mut self,
        conn: ConnId,
        id: u32,
        msg: &str,
        data: Option<&Value>,
        effects: &mut Vec<Effect>,
    ) {
        let Some(session) = self.sessions.get(&conn) else {
            return;
        };
        let mut send = |message| effects.push(Effect::Send { conn, message });

        if msg == AUTH {
            if session.authenticated {
                // Nothing to prove anymore: a Remote may send its token to a driver without one.
                send(outgoing::authenticated(id, &self.metadata));
                return;
            }
            let given = data.and_then(|d| d.get("token")).and_then(Value::as_str);
            let valid = match (&self.token, given) {
                (Some(expected), Some(given)) => token_matches(expected, given),
                _ => false,
            };
            if valid {
                self.authenticated(conn, id, effects);
            } else {
                info!(conn, "closing: authentication failed");
                send(outgoing::authentication_failed(id));
                effects.push(Effect::Close {
                    conn,
                    code: CLOSE_POLICY,
                });
            }
            return;
        }
        if !session.authenticated {
            send(outgoing::error(
                id,
                401,
                "UNAUTHORIZED",
                "authentication required",
            ));
            return;
        }

        match R2Request::from_str(msg) {
            Ok(R2Request::GetDriverVersion) => send(outgoing::driver_version(id, &self.metadata)),
            Ok(R2Request::GetDriverMetadata) => {
                send(outgoing::driver_metadata(id, &self.metadata));
            }
            // The Integration API answers this request with an event.
            Ok(R2Request::GetDeviceState) => send(outgoing::device_state(self.device_state)),
            Ok(_) | Err(_) => {
                debug!(conn, msg, "unsupported request");
                send(outgoing::error(
                    id,
                    501,
                    "NOT_IMPLEMENTED",
                    "unsupported request",
                ));
            }
        }
    }

    fn response(&mut self, conn: ConnId, req_id: u32, data: Option<Value>) {
        let Some(session) = self.sessions.get_mut(&conn) else {
            return;
        };
        let Some(request) = session.pending.remove(&req_id) else {
            debug!(conn, req_id, "response to no request");
            return;
        };
        let text = |key: &str| {
            let value = data.as_ref()?.get(key)?.as_str()?;
            Some(value.to_owned())
        };
        match request {
            DriverRequest::GetVersion => {
                session.remote.api_version = text("api");
                info!(
                    conn,
                    model = text("model"),
                    api = session.remote.api_version,
                    core = text("core"),
                    "Remote version"
                );
            }
            DriverRequest::GetSupportedEntityTypes => {
                session.remote.supported_entity_types = data.and_then(|data| {
                    let types = data.as_array()?.iter();
                    Some(
                        types
                            .filter_map(|t| t.as_str().map(str::to_owned))
                            .collect(),
                    )
                });
            }
            DriverRequest::GetLocalizationCfg => {
                session.remote.language = text("language_code");
            }
            _ => {}
        }
    }

    fn event(&mut self, conn: ConnId, msg: &str, effects: &mut Vec<Effect>) {
        let Some(session) = self.sessions.get_mut(&conn) else {
            return;
        };
        if !session.authenticated {
            return;
        }
        match R2Event::from_str(msg) {
            Ok(R2Event::EnterStandby) => session.standby = true,
            Ok(R2Event::ExitStandby) => session.standby = false,
            Ok(R2Event::Connect) => {}
            Ok(_) | Err(_) => {
                debug!(conn, msg, "ignored event");
                return;
            }
        }
        // After `connect` and after standby the Remote needs the current state.
        if session.receives_events() {
            let message = outgoing::device_state(self.device_state);
            effects.push(Effect::Send { conn, message });
        }
    }

    #[cfg(test)]
    fn remote(&self, conn: ConnId) -> Option<&RemoteInfo> {
        self.sessions.get(&conn).map(|session| &session.remote)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const TOKEN: &str = "s3cret";

    fn core(token: Option<&str>) -> Core {
        let metadata = DriverMetadata::new("example", "Example", "1.2.3").unwrap();
        Core::new(Arc::new(metadata), token.map(str::to_owned))
    }

    /// A core with one authenticated Remote per given connection id.
    fn core_with(conns: &[ConnId]) -> Core {
        let mut core = core(None);
        for &conn in conns {
            core.handle(Input::Connected {
                conn,
                header_auth: false,
            });
        }
        core
    }

    fn request(conn: ConnId, id: u32, msg: &str, data: Option<Value>) -> Input {
        let msg = msg.to_owned();
        Input::Message {
            conn,
            message: Incoming::Request { id, msg, data },
        }
    }

    fn event(conn: ConnId, msg: &str) -> Input {
        Input::Message {
            conn,
            message: Incoming::Event {
                msg: msg.to_owned(),
                data: None,
            },
        }
    }

    fn response(conn: ConnId, req_id: u32, msg: &str, data: Value) -> Input {
        Input::Message {
            conn,
            message: Incoming::Response {
                req_id,
                msg: msg.to_owned(),
                code: 200,
                data: Some(data),
            },
        }
    }

    fn malformed(conn: ConnId, id: Option<u32>) -> Input {
        Input::Invalid {
            conn,
            error: ParseError {
                id,
                reason: "missing field: msg",
            },
        }
    }

    /// The effects in a form that is easy to compare: what is sent to whom, and what is closed.
    fn summary(effects: &[Effect]) -> Vec<Value> {
        effects
            .iter()
            .map(|effect| match effect {
                Effect::Send { conn, message } => {
                    let m = serde_json::to_value(message).unwrap();
                    let mut s = json!({ "to": conn, "msg": m["msg"] });
                    for key in ["req_id", "id", "code"] {
                        if !m[key].is_null() {
                            s[key] = m[key].clone();
                        }
                    }
                    s
                }
                Effect::Close { conn, code } => json!({ "close": conn, "code": code }),
                Effect::StartAuthTimer { conn } => json!({ "auth_timer": conn }),
            })
            .collect()
    }

    fn data(effect: &Effect) -> Value {
        match effect {
            Effect::Send { message, .. } => message.msg_data.clone().unwrap_or(Value::Null),
            other => panic!("not a message: {other:?}"),
        }
    }

    /// What every Remote is sent once it is authenticated.
    fn welcome(conn: ConnId, req_id: u32) -> Vec<Value> {
        vec![
            json!({ "to": conn, "msg": "authentication", "req_id": req_id, "code": 200 }),
            json!({ "to": conn, "msg": "get_version", "id": 1 }),
            json!({ "to": conn, "msg": "get_supported_entity_types", "id": 2 }),
            json!({ "to": conn, "msg": "get_localization_cfg", "id": 3 }),
        ]
    }

    #[test]
    fn without_a_token_a_remote_is_authenticated_at_once() {
        let mut core = core(None);
        let effects = core.handle(Input::Connected {
            conn: 1,
            header_auth: false,
        });
        assert_eq!(summary(&effects), welcome(1, 0));
        assert_eq!(data(&effects[0])["version"]["driver"], "1.2.3");
    }

    #[test]
    fn a_header_token_authenticates() {
        let mut core = core(Some(TOKEN));
        let effects = core.handle(Input::Connected {
            conn: 1,
            header_auth: true,
        });
        assert_eq!(summary(&effects), welcome(1, 0));
    }

    #[test]
    fn message_authentication_with_the_right_token() {
        let mut core = core(Some(TOKEN));
        let effects = core.handle(Input::Connected {
            conn: 1,
            header_auth: false,
        });
        assert_eq!(
            summary(&effects),
            [
                json!({ "to": 1, "msg": "auth_required" }),
                json!({ "auth_timer": 1 })
            ]
        );
        assert_eq!(data(&effects[0])["version"]["driver"], "1.2.3");

        let effects = core.handle(request(1, 9, "auth", Some(json!({ "token": TOKEN }))));
        assert_eq!(summary(&effects), welcome(1, 9));

        // The timer of an authenticated Remote does nothing.
        assert!(core.handle(Input::AuthTimeout { conn: 1 }).is_empty());
    }

    #[test]
    fn message_authentication_with_a_wrong_or_missing_token() {
        for data in [Some(json!({ "token": "wrong" })), Some(json!({})), None] {
            let mut core = core(Some(TOKEN));
            core.handle(Input::Connected {
                conn: 1,
                header_auth: false,
            });
            let effects = core.handle(request(1, 9, "auth", data));
            assert_eq!(
                summary(&effects),
                [
                    json!({ "to": 1, "msg": "authentication", "req_id": 9, "code": 401 }),
                    json!({ "close": 1, "code": 1008 })
                ]
            );
        }
    }

    #[test]
    fn an_unauthenticated_remote_is_not_served() {
        let mut core = core(Some(TOKEN));
        core.handle(Input::Connected {
            conn: 1,
            header_auth: false,
        });

        let effects = core.handle(request(1, 4, "get_driver_metadata", None));
        assert_eq!(
            summary(&effects),
            [json!({ "to": 1, "msg": "result", "req_id": 4, "code": 401 })]
        );
        assert_eq!(data(&effects[0])["code"], "UNAUTHORIZED");

        assert!(core.handle(event(1, "connect")).is_empty());
        assert!(
            core.handle(Input::SetDeviceState(DeviceState::Connected))
                .is_empty()
        );

        let effects = core.handle(Input::AuthTimeout { conn: 1 });
        assert_eq!(summary(&effects), [json!({ "close": 1, "code": 1008 })]);
    }

    #[test]
    fn auth_from_an_authenticated_remote_succeeds() {
        let mut core = core_with(&[1]);
        let effects = core.handle(request(1, 2, "auth", Some(json!({ "token": "any" }))));
        assert_eq!(
            summary(&effects),
            [json!({ "to": 1, "msg": "authentication", "req_id": 2, "code": 200 })]
        );
    }

    #[test]
    fn driver_version_and_metadata() {
        let mut core = core_with(&[1]);

        let effects = core.handle(request(1, 7, "get_driver_version", None));
        assert_eq!(
            summary(&effects),
            [json!({ "to": 1, "msg": "driver_version", "req_id": 7, "code": 200 })]
        );
        assert_eq!(data(&effects[0])["name"], "example");
        assert_eq!(data(&effects[0])["version"]["driver"], "1.2.3");
        assert!(data(&effects[0])["version"]["api"].is_string());

        let effects = core.handle(request(1, 8, "get_driver_metadata", None));
        assert_eq!(
            summary(&effects),
            [json!({ "to": 1, "msg": "driver_metadata", "req_id": 8, "code": 200 })]
        );
        assert_eq!(data(&effects[0])["driver_id"], "example");
    }

    #[test]
    fn device_state_is_reported_on_request_and_on_connect() {
        let mut core = core_with(&[1]);

        let effects = core.handle(request(1, 7, "get_device_state", None));
        assert_eq!(
            summary(&effects),
            [json!({ "to": 1, "msg": "device_state" })]
        );
        assert_eq!(data(&effects[0])["state"], "DISCONNECTED");

        core.handle(Input::SetDeviceState(DeviceState::Connected));
        let effects = core.handle(event(1, "connect"));
        assert_eq!(
            summary(&effects),
            [json!({ "to": 1, "msg": "device_state" })]
        );
        assert_eq!(data(&effects[0])["state"], "CONNECTED");
    }

    #[test]
    fn unsupported_requests_get_501() {
        let mut core = core_with(&[1]);
        // Unknown, and known but not supported yet.
        for msg in ["make_coffee", "subscribe_events"] {
            let effects = core.handle(request(1, 3, msg, None));
            assert_eq!(
                summary(&effects),
                [json!({ "to": 1, "msg": "result", "req_id": 3, "code": 501 })]
            );
            assert_eq!(data(&effects[0])["code"], "NOT_IMPLEMENTED");
        }
    }

    #[test]
    fn malformed_messages_get_400_and_ten_in_a_row_close() {
        let mut core = core_with(&[1]);

        let effects = core.handle(malformed(1, Some(5)));
        assert_eq!(
            summary(&effects),
            [json!({ "to": 1, "msg": "result", "req_id": 5, "code": 400 })]
        );
        assert_eq!(data(&effects[0])["code"], "BAD_REQUEST");
        let effects = core.handle(malformed(1, None));
        assert_eq!(
            summary(&effects),
            [json!({ "to": 1, "msg": "result", "req_id": 0, "code": 400 })]
        );

        // A well-formed message resets the count: 9 more do not close, the 10th does.
        core.handle(event(1, "connect"));
        for _ in 0..9 {
            assert_eq!(core.handle(malformed(1, None)).len(), 1);
        }
        let effects = core.handle(malformed(1, None));
        assert_eq!(
            summary(&effects),
            [
                json!({ "to": 1, "msg": "result", "req_id": 0, "code": 400 }),
                json!({ "close": 1, "code": 1008 })
            ]
        );
    }

    #[test]
    fn unknown_events_and_responses_are_ignored() {
        let mut core = core_with(&[1]);
        assert!(core.handle(event(1, "something_new")).is_empty());
        assert!(core.handle(event(1, "disconnect")).is_empty());
        assert!(
            core.handle(response(1, 99, "version", json!({})))
                .is_empty()
        );
    }

    #[test]
    fn device_state_changes_are_broadcast_once() {
        let mut core = core_with(&[1, 2]);

        let effects = core.handle(Input::SetDeviceState(DeviceState::Error));
        assert_eq!(
            summary(&effects),
            [
                json!({ "to": 1, "msg": "device_state" }),
                json!({ "to": 2, "msg": "device_state" })
            ]
        );
        assert_eq!(data(&effects[0])["state"], "ERROR");

        assert!(
            core.handle(Input::SetDeviceState(DeviceState::Error))
                .is_empty()
        );
    }

    #[test]
    fn a_remote_in_standby_receives_no_events() {
        let mut core = core_with(&[1, 2]);
        assert!(core.handle(event(1, "enter_standby")).is_empty());

        let effects = core.handle(Input::SetDeviceState(DeviceState::Connected));
        assert_eq!(
            summary(&effects),
            [json!({ "to": 2, "msg": "device_state" })]
        );

        let effects = core.handle(event(1, "exit_standby"));
        assert_eq!(
            summary(&effects),
            [json!({ "to": 1, "msg": "device_state" })]
        );
        assert_eq!(data(&effects[0])["state"], "CONNECTED");
    }

    #[test]
    fn what_the_remote_reports_is_stored() {
        let mut core = core_with(&[1]);
        assert_eq!(core.remote(1), Some(&RemoteInfo::default()));

        let version = json!({ "model": "UCR3", "api": "0.20.0", "core": "2.9.0" });
        assert!(core.handle(response(1, 1, "version", version)).is_empty());
        let types = json!(["light", "switch", 7]);
        core.handle(response(1, 2, "supported_entity_types", types));
        let localization = json!({ "language_code": "de_CH", "country_code": "CH" });
        core.handle(response(1, 3, "localization_cfg", localization));

        assert_eq!(
            core.remote(1),
            Some(&RemoteInfo {
                api_version: Some("0.20.0".into()),
                supported_entity_types: Some(vec!["light".into(), "switch".into()]),
                language: Some("de_CH".into()),
            })
        );

        // An answer is taken once.
        core.handle(response(1, 1, "version", json!({ "api": "9.9.9" })));
        assert_eq!(
            core.remote(1).unwrap().api_version.as_deref(),
            Some("0.20.0")
        );
    }

    #[test]
    fn a_disconnected_remote_is_forgotten() {
        let mut core = core_with(&[1, 2]);
        assert!(core.handle(Input::Disconnected { conn: 1 }).is_empty());
        assert_eq!(core.remote(1), None);

        let effects = core.handle(Input::SetDeviceState(DeviceState::Connected));
        assert_eq!(
            summary(&effects),
            [json!({ "to": 2, "msg": "device_state" })]
        );
        // Late inputs for the connection are ignored.
        assert!(
            core.handle(request(1, 1, "get_driver_version", None))
                .is_empty()
        );
        assert!(core.handle(malformed(1, None)).is_empty());
        assert!(core.handle(Input::AuthTimeout { conn: 1 }).is_empty());
    }
}
