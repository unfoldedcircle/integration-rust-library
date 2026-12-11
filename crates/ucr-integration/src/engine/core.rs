//! The state of the driver and how it reacts to what Remotes and the driver do. No I/O.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::str::FromStr;
use std::sync::Arc;

use serde_json::{Map, Value};
use tracing::{debug, info};
use uc_api::intg::ws::{DriverRequest, R2Event, R2Request};
use uc_api::ws::WsMessage;

use crate::auth::token_matches;
use crate::entity::CommandError;
use crate::protocol::entity::{self as wire, EntityDef, EntityState};
use crate::protocol::{Incoming, ParseError, outgoing};
use crate::{DeviceState, DriverMetadata, Error};

/// Identifies a connection for as long as the driver runs.
pub(crate) type ConnId = u64;

/// WebSocket close code "policy violation".
pub(crate) const CLOSE_POLICY: u16 = 1008;
/// This many malformed messages in a row end a connection.
const MAX_MALFORMED: u8 = 10;
// The message name of the authentication request; not part of the `uc_api` name enums.
const AUTH: &str = "auth";
/// A Remote that lists this entity type understands `entity_available` and `entity_removed`.
const ENTITY_EVENTS_MARKER: &str = "webview";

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
    /// The driver removed an entity.
    RemoveEntity { id: String },
    /// The driver reported attributes of an entity.
    UpdateEntity {
        id: String,
        attributes: Map<String, Value>,
    },
    /// The handler of an entity finished a command of a Remote.
    CommandFinished {
        conn: ConnId,
        req_id: u32,
        result: Result<(), CommandError>,
    },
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
    /// Hand a command to the handler of an entity, and report [`Input::CommandFinished`].
    Dispatch(Dispatch),
}

/// A command of a Remote for an entity that exists.
#[derive(Debug, PartialEq)]
pub(crate) struct Dispatch {
    pub(crate) conn: ConnId,
    pub(crate) req_id: u32,
    pub(crate) entity_id: String,
    pub(crate) cmd_id: String,
    pub(crate) params: Map<String, Value>,
}

/// What a Remote reported about itself.
#[derive(Debug, Default, PartialEq)]
// The language is read by the change that adds setup flows.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) struct RemoteInfo {
    pub(crate) api_version: Option<String>,
    pub(crate) supported_entity_types: Option<Vec<String>>,
    pub(crate) language: Option<String>,
}

/// The entities a Remote wants to hear about. Ids of entities that do not exist are kept: the
/// subscription applies once such an entity is added.
#[derive(Debug, Default)]
struct Subscriptions {
    /// Whether the Remote subscribed to all entities.
    all: bool,
    /// The subscribed ids, or with `all` the ones that were unsubscribed again.
    ids: HashSet<String>,
}

impl Subscriptions {
    fn contains(&self, id: &str) -> bool {
        self.all != self.ids.contains(id)
    }

    /// Subscribes to the ids, or to all entities if there are none.
    fn subscribe(&mut self, ids: Vec<String>) {
        if ids.is_empty() {
            self.all = true;
            self.ids.clear();
        } else if self.all {
            ids.iter().for_each(|id| {
                self.ids.remove(id);
            });
        } else {
            self.ids.extend(ids);
        }
    }

    /// Unsubscribes from the ids, or from all entities if there are none.
    fn unsubscribe(&mut self, ids: Vec<String>) {
        if ids.is_empty() {
            self.all = false;
            self.ids.clear();
        } else if self.all {
            self.ids.extend(ids);
        } else {
            ids.iter().for_each(|id| {
                self.ids.remove(id);
            });
        }
    }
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
    subscriptions: Subscriptions,
    /// Subscribed entities whose attributes changed while the Remote was in standby.
    missed_changes: BTreeSet<String>,
    /// Entities that were added, redefined or removed while the Remote was in standby, with
    /// their type.
    missed_definitions: BTreeMap<String, String>,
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
            subscriptions: Subscriptions::default(),
            missed_changes: BTreeSet::new(),
            missed_definitions: BTreeMap::new(),
        }
    }

    /// Whether events may be sent to the Remote.
    fn receives_events(&self) -> bool {
        self.authenticated && !self.standby
    }

    /// Whether the Remote knows the entity type. A Remote that did not say what it knows is
    /// taken to know every type.
    fn supports(&self, entity_type: &str) -> bool {
        let types = self.remote.supported_entity_types.as_ref();
        types.is_none_or(|types| types.iter().any(|t| t == entity_type))
    }

    /// Whether the Remote is told when an entity of the type is added, redefined or removed.
    fn hears_about(&self, entity_type: &str) -> bool {
        let types = self.remote.supported_entity_types.as_ref();
        self.authenticated
            && types.is_some_and(|types| {
                types.iter().any(|t| t == ENTITY_EVENTS_MARKER)
                    && types.iter().any(|t| t == entity_type)
            })
    }
}

/// An entity of the driver.
#[derive(Debug)]
struct EntityRecord {
    def: EntityDef,
    /// The latest value of every attribute the driver reported.
    attributes: Map<String, Value>,
}

impl EntityRecord {
    fn state(&self) -> EntityState<'_> {
        self.state_with(&self.attributes)
    }

    fn state_with<'a>(&'a self, attributes: &'a Map<String, Value>) -> EntityState<'a> {
        EntityState {
            entity_type: &self.def.entity_type,
            entity_id: &self.def.entity_id,
            attributes,
        }
    }
}

/// The state of the driver.
pub(crate) struct Core {
    metadata: Arc<DriverMetadata>,
    token: Option<String>,
    device_state: DeviceState,
    // Both ordered, so that effects come in a defined order.
    sessions: BTreeMap<ConnId, Session>,
    entities: BTreeMap<String, EntityRecord>,
}

impl Core {
    pub(crate) fn new(metadata: Arc<DriverMetadata>, token: Option<String>) -> Self {
        Self {
            metadata,
            token,
            device_state: DeviceState::Disconnected,
            sessions: BTreeMap::new(),
            entities: BTreeMap::new(),
        }
    }

    /// Adds an entity with its first attributes.
    pub(crate) fn add_entity(
        &mut self,
        def: EntityDef,
        attributes: Map<String, Value>,
    ) -> Result<Vec<Effect>, Error> {
        if self.entities.contains_key(&def.entity_id) {
            return Err(Error::DuplicateEntity(def.entity_id));
        }
        let id = def.entity_id.clone();
        let entity_type = def.entity_type.clone();
        self.entities
            .insert(id.clone(), EntityRecord { def, attributes });

        let mut effects = Vec::new();
        self.announce(&id, &entity_type, &mut effects);
        // A Remote that subscribed to the id has the entity configured and no state for it.
        let attributes = self.entities[&id].attributes.clone();
        self.publish(&id, &attributes, &mut effects);
        Ok(effects)
    }

    /// Replaces the definition of an entity. Its attributes are kept.
    pub(crate) fn redefine_entity(&mut self, def: EntityDef) -> Result<Vec<Effect>, Error> {
        let Some(record) = self.entities.get_mut(&def.entity_id) else {
            return Err(Error::UnknownEntity(def.entity_id));
        };
        let id = def.entity_id.clone();
        let entity_type = def.entity_type.clone();
        record.def = def;

        let mut effects = Vec::new();
        self.announce(&id, &entity_type, &mut effects);
        Ok(effects)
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
            Input::RemoveEntity { id } => {
                if let Some(record) = self.entities.remove(&id) {
                    for session in self.sessions.values_mut() {
                        session.missed_changes.remove(&id);
                    }
                    self.announce(&id, &record.def.entity_type, &mut effects);
                }
            }
            Input::UpdateEntity { id, attributes } => {
                let Some(record) = self.entities.get_mut(&id) else {
                    return effects;
                };
                let changed: Map<String, Value> = attributes
                    .into_iter()
                    .filter(|(name, value)| record.attributes.get(name) != Some(value))
                    .collect();
                record.attributes.extend(changed.clone());
                self.publish(&id, &changed, &mut effects);
            }
            Input::CommandFinished {
                conn,
                req_id,
                result,
            } => {
                if self.sessions.contains_key(&conn) {
                    let message = match result {
                        Ok(()) => outgoing::ok(req_id),
                        Err(e) => outgoing::error(req_id, e.status(), e.code(), &e.to_string()),
                    };
                    effects.push(Effect::Send { conn, message });
                }
            }
        }
        effects
    }

    /// Tells the Remotes that an entity was added or redefined, or removed if it does not
    /// exist anymore. A Remote in standby is told when it wakes up.
    fn announce(&mut self, id: &str, entity_type: &str, effects: &mut Vec<Effect>) {
        let record = self.entities.get(id);
        for (&conn, session) in &mut self.sessions {
            if !session.hears_about(entity_type) {
                continue;
            }
            if session.standby {
                session
                    .missed_definitions
                    .insert(id.to_owned(), entity_type.to_owned());
                continue;
            }
            let message = match record {
                Some(record) => outgoing::entity_available(&record.def),
                None => outgoing::entity_removed(entity_type, id),
            };
            effects.push(Effect::Send { conn, message });
        }
    }

    /// Sends changed attributes of an entity to the Remotes that subscribed to it. For a Remote
    /// in standby the entity is remembered instead.
    fn publish(&mut self, id: &str, changed: &Map<String, Value>, effects: &mut Vec<Effect>) {
        let Some(record) = self.entities.get(id) else {
            return;
        };
        if changed.is_empty() {
            return;
        }
        for (&conn, session) in &mut self.sessions {
            if !session.authenticated || !session.subscriptions.contains(id) {
                continue;
            }
            if session.standby {
                session.missed_changes.insert(id.to_owned());
            } else {
                let message = outgoing::entity_change(&record.state_with(changed));
                effects.push(Effect::Send { conn, message });
            }
        }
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
        let Some(session) = self.sessions.get_mut(&conn) else {
            return;
        };
        let mut send = |message| effects.push(Effect::Send { conn, message });
        let bad_request = || outgoing::error(id, 400, "BAD_REQUEST", "invalid msg_data");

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
            Ok(R2Request::GetAvailableEntities) => {
                let Some(request) = wire::data::<wire::AvailableEntities>(data) else {
                    return send(bad_request());
                };
                let entity_type = request.entity_type();
                let entities = self.entities.values().map(|record| &record.def);
                let entities = entities.filter(|def| {
                    session.supports(&def.entity_type)
                        && entity_type.is_none_or(|t| t == def.entity_type)
                });
                send(outgoing::available_entities(
                    id,
                    request.filter.as_ref(),
                    entities,
                ));
            }
            Ok(R2Request::SubscribeEvents) => match wire::data::<wire::EntityIds>(data) {
                Some(request) => {
                    session.subscriptions.subscribe(request.entity_ids);
                    send(outgoing::ok(id));
                }
                None => send(bad_request()),
            },
            Ok(R2Request::UnsubscribeEvents) => match wire::data::<wire::EntityIds>(data) {
                Some(request) => {
                    session.subscriptions.unsubscribe(request.entity_ids);
                    send(outgoing::ok(id));
                }
                None => send(bad_request()),
            },
            Ok(R2Request::GetEntityStates) => {
                let subscribed = self.entities.values();
                let subscribed =
                    subscribed.filter(|r| session.subscriptions.contains(&r.def.entity_id));
                let states: Vec<_> = subscribed.map(EntityRecord::state).collect();
                // The response contains what the Remote missed.
                session.missed_changes.clear();
                send(outgoing::entity_states(id, &states));
            }
            Ok(R2Request::EntityCommand) => {
                let Some(command) = wire::data::<wire::EntityCommand>(data) else {
                    return send(bad_request());
                };
                if !self.entities.contains_key(&command.entity_id) {
                    debug!(
                        conn,
                        entity = command.entity_id,
                        "command for an unknown entity"
                    );
                    return send(outgoing::error(id, 404, "NOT_FOUND", "unknown entity"));
                }
                effects.push(Effect::Dispatch(Dispatch {
                    conn,
                    req_id: id,
                    entity_id: command.entity_id,
                    cmd_id: command.cmd_id,
                    params: command.params.unwrap_or_default(),
                }));
            }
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
        let mut send = |message| effects.push(Effect::Send { conn, message });
        match R2Event::from_str(msg) {
            Ok(R2Event::EnterStandby) => session.standby = true,
            Ok(R2Event::Connect) => {
                if !session.standby {
                    send(outgoing::device_state(self.device_state));
                }
            }
            Ok(R2Event::ExitStandby) => {
                session.standby = false;
                // What the Remote missed: the device state, then entities, then their states.
                send(outgoing::device_state(self.device_state));
                for (id, entity_type) in std::mem::take(&mut session.missed_definitions) {
                    match self.entities.get(&id) {
                        Some(record) => send(outgoing::entity_available(&record.def)),
                        None => send(outgoing::entity_removed(&entity_type, &id)),
                    }
                }
                for id in std::mem::take(&mut session.missed_changes) {
                    if let Some(record) = self.entities.get(&id)
                        && session.subscriptions.contains(&id)
                    {
                        send(outgoing::entity_change(&record.state()));
                    }
                }
            }
            Ok(_) | Err(_) => debug!(conn, msg, "ignored event"),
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
                Effect::Dispatch(dispatch) => json!({
                    "dispatch": dispatch.entity_id,
                    "cmd_id": dispatch.cmd_id,
                    "params": dispatch.params,
                    "from": dispatch.conn,
                    "req_id": dispatch.req_id,
                }),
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
        for msg in ["make_coffee", "setup_driver"] {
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

    // ---- entities ------------------------------------------------------------------------

    use crate::entity::{Button, Entity, EntityKind, Raw, RawUpdate, Switch, SwitchState};

    const ALL_TYPES: [&str; 3] = ["switch", "button", "webview"];

    /// Lets the Remote report the entity types it supports. `webview` among them means that it
    /// understands `entity_available` and `entity_removed`.
    fn report_types(core: &mut Core, conn: ConnId, types: &[&str]) {
        core.handle(response(conn, 2, "supported_entity_types", json!(types)));
    }

    fn add<K: EntityKind>(core: &mut Core, entity: Entity<K>) -> Vec<Effect> {
        core.add_entity(entity.def, entity.attributes).unwrap()
    }

    fn update(core: &mut Core, id: &str, attributes: Value) -> Vec<Effect> {
        core.handle(Input::UpdateEntity {
            id: id.to_owned(),
            attributes: attributes.as_object().unwrap().clone(),
        })
    }

    fn remove(core: &mut Core, id: &str) -> Vec<Effect> {
        core.handle(Input::RemoveEntity { id: id.to_owned() })
    }

    fn subscribe(core: &mut Core, conn: ConnId, ids: &[&str]) {
        let effects = core.handle(request(
            conn,
            50,
            "subscribe_events",
            Some(json!({ "entity_ids": ids })),
        ));
        assert_eq!(
            summary(&effects),
            [json!({ "to": conn, "msg": "result", "req_id": 50, "code": 200 })]
        );
    }

    /// The entity ids and attributes of the `entity_change` events, with their receivers.
    fn changes(effects: &[Effect]) -> Vec<Value> {
        effects
            .iter()
            .map(|effect| match effect {
                Effect::Send { conn, message }
                    if message.msg.as_deref() == Some("entity_change") =>
                {
                    let data = message.msg_data.as_ref().unwrap();
                    json!({ "to": conn, "id": data["entity_id"], "attributes": data["attributes"] })
                }
                other => panic!("not an entity_change: {other:?}"),
            })
            .collect()
    }

    /// The ids of the entities in an `available_entities` or `entity_states` response.
    fn ids(effects: &[Effect]) -> Vec<String> {
        assert_eq!(effects.len(), 1, "{effects:?}");
        let data = data(&effects[0]);
        let list = data.get("available_entities").unwrap_or(&data);
        let ids = list.as_array().unwrap().iter();
        ids.map(|e| e["entity_id"].as_str().unwrap().to_owned())
            .collect()
    }

    #[test]
    fn subscriptions() {
        let mut s = Subscriptions::default();
        assert!(!s.contains("a"));

        s.subscribe(vec!["a".into(), "b".into()]);
        assert!(s.contains("a") && s.contains("b") && !s.contains("c"));
        s.unsubscribe(vec!["a".into()]);
        assert!(!s.contains("a") && s.contains("b"));

        // Without ids: all entities.
        s.subscribe(Vec::new());
        assert!(s.contains("a") && s.contains("anything"));
        s.unsubscribe(vec!["a".into()]);
        assert!(!s.contains("a") && s.contains("b"));
        s.subscribe(vec!["a".into()]);
        assert!(s.contains("a"));
        s.unsubscribe(Vec::new());
        assert!(!s.contains("a") && !s.contains("b"));
    }

    #[test]
    fn an_added_entity_is_available_and_its_id_is_unique() {
        let mut core = core_with(&[1]);
        assert!(add(&mut core, Switch::entity("switch.desk", "Desk")).is_empty());

        let duplicate = Button::entity("switch.desk", "Other");
        let error = core
            .add_entity(duplicate.def, duplicate.attributes)
            .unwrap_err();
        assert!(matches!(error, Error::DuplicateEntity(id) if id == "switch.desk"));

        let effects = core.handle(request(1, 4, "get_available_entities", None));
        assert_eq!(
            summary(&effects),
            [json!({ "to": 1, "msg": "available_entities", "req_id": 4, "code": 200 })]
        );
        assert_eq!(
            data(&effects[0]),
            json!({ "available_entities": [{
                "entity_id": "switch.desk",
                "entity_type": "switch",
                "name": { "en": "Desk" },
                "features": ["on_off"]
            }] })
        );
    }

    #[test]
    fn available_entities_can_be_filtered_by_type() {
        let mut core = core_with(&[1]);
        add(&mut core, Switch::entity("s", "S"));
        add(&mut core, Button::entity("b", "B"));

        let effects = core.handle(request(1, 4, "get_available_entities", Some(json!({}))));
        assert_eq!(ids(&effects), ["b", "s"]);

        let filter = json!({ "filter": { "entity_type": "button" } });
        let effects = core.handle(request(1, 5, "get_available_entities", Some(filter)));
        assert_eq!(ids(&effects), ["b"]);
        assert_eq!(
            data(&effects[0])["filter"],
            json!({ "entity_type": "button" })
        );

        let effects = core.handle(request(1, 6, "get_available_entities", Some(json!("x"))));
        assert_eq!(
            summary(&effects),
            [json!({ "to": 1, "msg": "result", "req_id": 6, "code": 400 })]
        );
    }

    #[test]
    fn a_remote_is_offered_only_the_types_it_supports() {
        let mut core = core_with(&[1, 2]);
        report_types(&mut core, 1, &["switch"]);
        add(&mut core, Switch::entity("s", "S"));
        add(&mut core, Raw::entity("ir_emitter", "ir", "IR"));

        let effects = core.handle(request(1, 4, "get_available_entities", None));
        assert_eq!(ids(&effects), ["s"]);
        // A Remote that did not report its types is offered everything.
        let effects = core.handle(request(2, 4, "get_available_entities", None));
        assert_eq!(ids(&effects), ["ir", "s"]);
    }

    #[test]
    fn remotes_that_understand_it_are_told_about_entity_changes() {
        let mut core = core_with(&[1, 2, 3]);
        report_types(&mut core, 1, &ALL_TYPES);
        report_types(&mut core, 2, &["switch", "button"]); // An older Remote: no marker.
        report_types(&mut core, 3, &["button", "webview"]); // Does not know switches.

        let effects = add(&mut core, Switch::entity("s", "S"));
        assert_eq!(
            summary(&effects),
            [json!({ "to": 1, "msg": "entity_available" })]
        );
        assert_eq!(data(&effects[0])["entity_id"], "s");

        let redefined = Switch::entity("s", "New name");
        let effects = core.redefine_entity(redefined.def).unwrap();
        assert_eq!(
            summary(&effects),
            [json!({ "to": 1, "msg": "entity_available" })]
        );
        assert_eq!(data(&effects[0])["name"], json!({ "en": "New name" }));

        let effects = remove(&mut core, "s");
        assert_eq!(
            summary(&effects),
            [json!({ "to": 1, "msg": "entity_removed" })]
        );
        assert_eq!(
            data(&effects[0]),
            json!({ "entity_type": "switch", "entity_id": "s" })
        );

        // Removed means gone, also for a second removal and for a new definition.
        assert!(remove(&mut core, "s").is_empty());
        let error = core
            .redefine_entity(Switch::entity("s", "S").def)
            .unwrap_err();
        assert!(matches!(error, Error::UnknownEntity(id) if id == "s"));
        assert!(ids(&core.handle(request(1, 4, "get_available_entities", None))).is_empty());
    }

    #[test]
    fn redefining_keeps_attributes_and_subscriptions() {
        let mut core = core_with(&[1]);
        add(
            &mut core,
            Switch::entity("s", "S").with_attributes(SwitchState::On),
        );
        subscribe(&mut core, 1, &["s"]);

        core.redefine_entity(Switch::entity("s", "New").def)
            .unwrap();
        let effects = core.handle(request(1, 4, "get_entity_states", None));
        assert_eq!(
            data(&effects[0]),
            json!([{ "entity_type": "switch", "entity_id": "s", "attributes": { "state": "ON" } }])
        );
    }

    #[test]
    fn entity_changes_during_standby_are_told_afterwards() {
        let mut core = core_with(&[1]);
        report_types(&mut core, 1, &ALL_TYPES);
        add(&mut core, Switch::entity("old", "Old"));
        core.handle(event(1, "enter_standby"));

        assert!(add(&mut core, Switch::entity("new", "New")).is_empty());
        assert!(add(&mut core, Button::entity("short-lived", "Short")).is_empty());
        assert!(remove(&mut core, "short-lived").is_empty());
        assert!(remove(&mut core, "old").is_empty());

        let effects = core.handle(event(1, "exit_standby"));
        assert_eq!(
            summary(&effects),
            [
                json!({ "to": 1, "msg": "device_state" }),
                json!({ "to": 1, "msg": "entity_available" }),
                json!({ "to": 1, "msg": "entity_removed" }),
                json!({ "to": 1, "msg": "entity_removed" }),
            ]
        );
        assert_eq!(data(&effects[1])["entity_id"], "new");
        assert_eq!(data(&effects[2])["entity_id"], "old");
        assert_eq!(data(&effects[3])["entity_id"], "short-lived");
        // Told once.
        core.handle(event(1, "enter_standby"));
        let effects = core.handle(event(1, "exit_standby"));
        assert_eq!(
            summary(&effects),
            [json!({ "to": 1, "msg": "device_state" })]
        );
    }

    #[test]
    fn attributes_are_kept_without_a_remote() {
        let mut core = core(None);
        add(&mut core, Switch::entity("s", "S"));
        assert!(update(&mut core, "s", json!({ "state": "ON" })).is_empty());
        // An update for an entity that does not exist is ignored.
        assert!(update(&mut core, "nothing", json!({ "state": "ON" })).is_empty());

        core.handle(Input::Connected {
            conn: 1,
            header_auth: false,
        });
        subscribe(&mut core, 1, &["s"]);
        let effects = core.handle(request(1, 4, "get_entity_states", None));
        assert_eq!(
            summary(&effects),
            [json!({ "to": 1, "msg": "entity_states", "req_id": 4, "code": 200 })]
        );
        assert_eq!(
            data(&effects[0]),
            json!([{ "entity_type": "switch", "entity_id": "s", "attributes": { "state": "ON" } }])
        );
    }

    #[test]
    fn each_remote_has_its_own_subscriptions() {
        let mut core = core_with(&[1, 2, 3]);
        add(&mut core, Switch::entity("a", "A"));
        add(&mut core, Switch::entity("b", "B"));
        subscribe(&mut core, 1, &["a"]);
        subscribe(&mut core, 2, &["b"]);
        subscribe(&mut core, 3, &[]); // All entities.

        let effects = update(&mut core, "a", json!({ "state": "ON" }));
        let on = json!({ "state": "ON" });
        assert_eq!(
            changes(&effects),
            [
                json!({ "to": 1, "id": "a", "attributes": on }),
                json!({ "to": 3, "id": "a", "attributes": on })
            ]
        );

        let unsubscribe = json!({ "entity_ids": ["a"] });
        let effects = core.handle(request(1, 9, "unsubscribe_events", Some(unsubscribe)));
        assert_eq!(
            summary(&effects),
            [json!({ "to": 1, "msg": "result", "req_id": 9, "code": 200 })]
        );
        let effects = update(&mut core, "a", json!({ "state": "OFF" }));
        assert_eq!(
            changes(&effects),
            [json!({ "to": 3, "id": "a", "attributes": { "state": "OFF" } })]
        );

        let invalid = json!({ "entity_ids": 5 });
        let effects = core.handle(request(1, 9, "subscribe_events", Some(invalid)));
        assert_eq!(
            summary(&effects),
            [json!({ "to": 1, "msg": "result", "req_id": 9, "code": 400 })]
        );
    }

    #[test]
    fn a_subscription_applies_to_an_entity_that_is_added_later() {
        let mut core = core_with(&[1]);
        subscribe(&mut core, 1, &["later"]);

        // With attributes, the Remote gets them at once.
        let effects = add(
            &mut core,
            Switch::entity("later", "Later").with_attributes(SwitchState::Off),
        );
        assert_eq!(
            changes(&effects),
            [json!({ "to": 1, "id": "later", "attributes": { "state": "OFF" } })]
        );
        let effects = update(&mut core, "later", json!({ "state": "ON" }));
        assert_eq!(changes(&effects).len(), 1);

        // Without attributes there is nothing to send yet.
        subscribe(&mut core, 1, &["bare"]);
        assert!(add(&mut core, Switch::entity("bare", "Bare")).is_empty());
    }

    #[test]
    fn only_changed_attributes_are_sent() {
        let mut core = core_with(&[1]);
        let sensor = Raw::entity("sensor", "t", "T")
            .with_attributes(RawUpdate::new().set("state", "ON").set("value", 20));
        add(&mut core, sensor);
        subscribe(&mut core, 1, &["t"]);

        let effects = update(&mut core, "t", json!({ "state": "ON", "value": 21 }));
        assert_eq!(
            changes(&effects),
            [json!({ "to": 1, "id": "t", "attributes": { "value": 21 } })]
        );
        assert!(update(&mut core, "t", json!({ "state": "ON", "value": 21 })).is_empty());

        // A new attribute is a change, and the states contain everything.
        let effects = update(&mut core, "t", json!({ "unit": "°C" }));
        assert_eq!(changes(&effects).len(), 1);
        let effects = core.handle(request(1, 4, "get_entity_states", None));
        assert_eq!(
            data(&effects[0])[0]["attributes"],
            json!({ "state": "ON", "value": 21, "unit": "°C" })
        );
    }

    #[test]
    fn entity_states_are_those_of_the_subscribed_entities() {
        let mut core = core_with(&[1]);
        add(
            &mut core,
            Switch::entity("a", "A").with_attributes(SwitchState::On),
        );
        add(
            &mut core,
            Switch::entity("b", "B").with_attributes(SwitchState::Off),
        );

        assert!(ids(&core.handle(request(1, 4, "get_entity_states", None))).is_empty());
        subscribe(&mut core, 1, &["b", "does-not-exist"]);
        assert_eq!(
            ids(&core.handle(request(1, 5, "get_entity_states", None))),
            ["b"]
        );
    }

    #[test]
    fn changes_during_standby_are_sent_afterwards() {
        let mut core = core_with(&[1]);
        add(
            &mut core,
            Switch::entity("a", "A").with_attributes(SwitchState::Off),
        );
        add(
            &mut core,
            Switch::entity("b", "B").with_attributes(SwitchState::Off),
        );
        add(
            &mut core,
            Switch::entity("c", "C").with_attributes(SwitchState::Off),
        );
        subscribe(&mut core, 1, &["a", "c"]);
        core.handle(event(1, "enter_standby"));

        assert!(update(&mut core, "a", json!({ "state": "ON" })).is_empty());
        assert!(update(&mut core, "a", json!({ "state": "OFF" })).is_empty());
        assert!(update(&mut core, "b", json!({ "state": "ON" })).is_empty());
        assert!(update(&mut core, "c", json!({ "state": "ON" })).is_empty());
        assert!(remove(&mut core, "c").is_empty());

        let effects = core.handle(event(1, "exit_standby"));
        assert_eq!(
            summary(&effects),
            [
                json!({ "to": 1, "msg": "device_state" }),
                json!({ "to": 1, "msg": "entity_change" })
            ]
        );
        // One event with the current attributes; nothing for what was not subscribed or is gone.
        assert_eq!(
            data(&effects[1]),
            json!({ "entity_type": "switch", "entity_id": "a", "attributes": { "state": "OFF" } })
        );
        core.handle(event(1, "enter_standby"));
        let effects = core.handle(event(1, "exit_standby"));
        assert_eq!(
            summary(&effects),
            [json!({ "to": 1, "msg": "device_state" })]
        );
    }

    #[test]
    fn entity_states_deliver_what_was_missed() {
        let mut core = core_with(&[1]);
        add(&mut core, Switch::entity("a", "A"));
        subscribe(&mut core, 1, &["a"]);
        core.handle(event(1, "enter_standby"));
        update(&mut core, "a", json!({ "state": "ON" }));

        let effects = core.handle(request(1, 4, "get_entity_states", None));
        assert_eq!(data(&effects[0])[0]["attributes"], json!({ "state": "ON" }));
        let effects = core.handle(event(1, "exit_standby"));
        assert_eq!(
            summary(&effects),
            [json!({ "to": 1, "msg": "device_state" })]
        );
    }

    #[test]
    fn a_command_for_an_entity_is_dispatched() {
        let mut core = core_with(&[1]);
        add(&mut core, Switch::entity("s", "S"));

        let command = json!({ "entity_type": "switch", "entity_id": "s", "cmd_id": "on" });
        let effects = core.handle(request(1, 4, "entity_command", Some(command)));
        assert_eq!(
            summary(&effects),
            [json!({ "dispatch": "s", "cmd_id": "on", "params": {}, "from": 1, "req_id": 4 })]
        );

        let command = json!({ "entity_id": "s", "cmd_id": "on", "params": { "brightness": 50 } });
        let effects = core.handle(request(1, 5, "entity_command", Some(command)));
        assert_eq!(summary(&effects)[0]["params"], json!({ "brightness": 50 }));
    }

    #[test]
    fn an_invalid_command_is_not_dispatched() {
        let mut core = core_with(&[1]);
        add(&mut core, Switch::entity("s", "S"));
        let cases = [
            (
                Some(json!({ "entity_id": "unknown", "cmd_id": "on" })),
                404,
                "NOT_FOUND",
            ),
            (Some(json!({ "cmd_id": "on" })), 400, "BAD_REQUEST"),
            (Some(json!({ "entity_id": "s" })), 400, "BAD_REQUEST"),
            (None, 400, "BAD_REQUEST"),
        ];
        for (command, status, code) in cases {
            let effects = core.handle(request(1, 4, "entity_command", command));
            assert_eq!(
                summary(&effects),
                [json!({ "to": 1, "msg": "result", "req_id": 4, "code": status })]
            );
            assert_eq!(data(&effects[0])["code"], code);
        }
    }

    #[test]
    fn a_finished_command_is_answered() {
        let mut core = core_with(&[1]);
        let finished = |core: &mut Core, result| {
            core.handle(Input::CommandFinished {
                conn: 1,
                req_id: 4,
                result,
            })
        };

        let effects = finished(&mut core, Ok(()));
        assert_eq!(
            summary(&effects),
            [json!({ "to": 1, "msg": "result", "req_id": 4, "code": 200 })]
        );

        let errors = [
            (CommandError::BadRequest("x".into()), 400),
            (CommandError::NotFound("x".into()), 404),
            (CommandError::Timeout, 408),
            (CommandError::NotImplemented("x".into()), 501),
            (CommandError::ServiceUnavailable("offline".into()), 503),
            (CommandError::Failed("x".into()), 500),
        ];
        for (error, status) in errors {
            let (code, text) = (error.code(), error.to_string());
            let effects = finished(&mut core, Err(error));
            assert_eq!(
                summary(&effects),
                [json!({ "to": 1, "msg": "result", "req_id": 4, "code": status })]
            );
            assert_eq!(data(&effects[0]), json!({ "code": code, "message": text }));
        }

        // The Remote is gone: nothing to answer.
        core.handle(Input::Disconnected { conn: 1 });
        assert!(finished(&mut core, Ok(())).is_empty());
    }
}
