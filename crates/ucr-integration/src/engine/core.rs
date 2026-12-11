//! The state of the driver and how it reacts to what Remotes and the driver do. No I/O.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::str::FromStr;
use std::sync::Arc;

use serde_json::{Map, Value};
use tracing::{debug, info};
use uc_api::intg::ws::{DriverRequest, R2Event, R2Request};
use uc_api::ws::WsMessage;

use crate::auth::token_matches;
use crate::device::DeviceConnection;
use crate::entity::{CommandError, STATE, UNAVAILABLE, UNKNOWN};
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
    /// The driver set the connection of a device.
    SetConnection {
        device: String,
        connection: DeviceConnection,
    },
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
    /// Tell the driver whether a device is wanted.
    Wanted { device: String, wanted: bool },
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
    /// Cleared by the `disconnect` event of the Remote, set by `connect`.
    connected: bool,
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
            connected: true,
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

    /// Whether the Remote uses the entities it subscribed to at the moment.
    fn uses_entities(&self) -> bool {
        self.authenticated && !self.standby && self.connected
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
    /// The device the entity belongs to.
    device: Option<String>,
}

/// A device of the driver.
#[derive(Debug)]
struct DeviceRecord {
    connection: DeviceConnection,
    entities: BTreeSet<String>,
    /// Whether a Remote uses one of the entities, as the driver was told last.
    wanted: bool,
}

/// The attributes of an entity as Remotes see them: unavailable if its device is.
fn effective(
    devices: &BTreeMap<String, DeviceRecord>,
    record: &EntityRecord,
) -> Map<String, Value> {
    let device = record.device.as_ref().and_then(|d| devices.get(d));
    let mut attributes = record.attributes.clone();
    if device.is_some_and(|device| device.connection.hides_entities()) {
        attributes.insert(STATE.to_owned(), UNAVAILABLE.into());
    }
    attributes
}

/// The state of the driver.
pub(crate) struct Core {
    metadata: Arc<DriverMetadata>,
    token: Option<String>,
    device_state: DeviceState,
    // All ordered, so that effects come in a defined order.
    sessions: BTreeMap<ConnId, Session>,
    entities: BTreeMap<String, EntityRecord>,
    devices: BTreeMap<String, DeviceRecord>,
}

impl Core {
    pub(crate) fn new(metadata: Arc<DriverMetadata>, token: Option<String>) -> Self {
        Self {
            metadata,
            token,
            device_state: DeviceState::Disconnected,
            sessions: BTreeMap::new(),
            entities: BTreeMap::new(),
            devices: BTreeMap::new(),
        }
    }

    /// Adds a device. It is disconnected and has no entities.
    pub(crate) fn add_device(&mut self, id: String) -> Result<(), Error> {
        if self.devices.contains_key(&id) {
            return Err(Error::DuplicateDevice(id));
        }
        let device = DeviceRecord {
            connection: DeviceConnection::Disconnected,
            entities: BTreeSet::new(),
            wanted: false,
        };
        self.devices.insert(id, device);
        Ok(())
    }

    /// Removes a device with its entities. Returns the ids of the entities.
    pub(crate) fn remove_device(&mut self, id: &str) -> (Vec<String>, Vec<Effect>) {
        let mut effects = Vec::new();
        let Some(device) = self.devices.remove(id) else {
            return (Vec::new(), effects);
        };
        for entity in &device.entities {
            self.remove_entity(entity, &mut effects);
        }
        self.aggregate_device_state(&mut effects);
        (device.entities.into_iter().collect(), effects)
    }

    /// Adds an entity with its first attributes, to a device or on its own.
    pub(crate) fn add_entity(
        &mut self,
        def: EntityDef,
        attributes: Map<String, Value>,
        device: Option<String>,
    ) -> Result<Vec<Effect>, Error> {
        if self.entities.contains_key(&def.entity_id) {
            return Err(Error::DuplicateEntity(def.entity_id));
        }
        let id = def.entity_id.clone();
        let entity_type = def.entity_type.clone();
        if let Some(device) = &device {
            let Some(device) = self.devices.get_mut(device) else {
                return Err(Error::UnknownDevice(device.clone()));
            };
            device.entities.insert(id.clone());
        }
        let record = EntityRecord {
            def,
            attributes,
            device,
        };
        self.entities.insert(id.clone(), record);

        let mut effects = Vec::new();
        self.announce(&id, &entity_type, &mut effects);
        // A Remote that subscribed to the id has the entity configured and no state for it.
        let attributes = effective(&self.devices, &self.entities[&id]);
        self.send_change(&id, &attributes, &mut effects);
        self.refresh_wanted(&mut effects);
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
            Input::SetDeviceState(state) => self.set_device_state(state, &mut effects),
            Input::RemoveEntity { id } => self.remove_entity(&id, &mut effects),
            Input::SetConnection { device, connection } => {
                self.set_connection(&device, connection, &mut effects);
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
                self.publish(&id, changed, &mut effects);
                return effects;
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
                return effects;
            }
        }
        // Everything but the two frequent inputs above can change whether a device is wanted.
        self.refresh_wanted(&mut effects);
        effects
    }

    /// Sets the device state of the driver and tells the Remotes if it changed.
    fn set_device_state(&mut self, state: DeviceState, effects: &mut Vec<Effect>) {
        if state == self.device_state {
            return;
        }
        self.device_state = state;
        for (&conn, session) in &self.sessions {
            if session.receives_events() {
                let message = outgoing::device_state(state);
                effects.push(Effect::Send { conn, message });
            }
        }
    }

    /// Sets the device state of the driver from the connections of its devices.
    fn aggregate_device_state(&mut self, effects: &mut Vec<Effect>) {
        let any = |connection| self.devices.values().any(|d| d.connection == connection);
        let state = if any(DeviceConnection::Connected) {
            DeviceState::Connected
        } else if any(DeviceConnection::Connecting) {
            DeviceState::Connecting
        } else if any(DeviceConnection::Unreachable) {
            DeviceState::Error
        } else {
            DeviceState::Disconnected
        };
        self.set_device_state(state, effects);
    }

    fn set_connection(
        &mut self,
        id: &str,
        connection: DeviceConnection,
        effects: &mut Vec<Effect>,
    ) {
        let Some(device) = self.devices.get_mut(id) else {
            return;
        };
        let before = std::mem::replace(&mut device.connection, connection);
        if before == connection {
            return;
        }
        if before.hides_entities() != connection.hides_entities() {
            // The entities become unavailable, or show their state again.
            for entity in device.entities.clone() {
                let attributes = effective(&self.devices, &self.entities[&entity]);
                let state = attributes.get(STATE).cloned().unwrap_or(UNKNOWN.into());
                let state = Map::from_iter([(STATE.to_owned(), state)]);
                self.send_change(&entity, &state, effects);
            }
        }
        self.aggregate_device_state(effects);
    }

    fn remove_entity(&mut self, id: &str, effects: &mut Vec<Effect>) {
        let Some(record) = self.entities.remove(id) else {
            return;
        };
        if let Some(device) = record.device.and_then(|d| self.devices.get_mut(&d)) {
            device.entities.remove(id);
        }
        for session in self.sessions.values_mut() {
            session.missed_changes.remove(id);
        }
        self.announce(id, &record.def.entity_type, effects);
    }

    /// Tells the driver for which devices it changed whether a Remote uses them.
    fn refresh_wanted(&mut self, effects: &mut Vec<Effect>) {
        for (id, device) in &mut self.devices {
            let uses = |session: &Session| {
                let mut entities = device.entities.iter();
                session.uses_entities() && entities.any(|e| session.subscriptions.contains(e))
            };
            let wanted = self.sessions.values().any(uses);
            if wanted != device.wanted {
                device.wanted = wanted;
                let device = id.clone();
                effects.push(Effect::Wanted { device, wanted });
            }
        }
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

    /// Sends attributes the driver changed to the Remotes that subscribed to the entity. While
    /// the entity is unavailable, its state is kept and not sent.
    fn publish(&mut self, id: &str, mut changed: Map<String, Value>, effects: &mut Vec<Effect>) {
        let device = self.entities.get(id).and_then(|r| r.device.as_ref());
        let device = device.and_then(|d| self.devices.get(d));
        if device.is_some_and(|device| device.connection.hides_entities()) {
            changed.remove(STATE);
        }
        self.send_change(id, &changed, effects);
    }

    /// Sends attributes of an entity to the Remotes that subscribed to it. For a Remote in
    /// standby the entity is remembered instead.
    fn send_change(&mut self, id: &str, changed: &Map<String, Value>, effects: &mut Vec<Effect>) {
        let Some(record) = self.entities.get(id) else {
            return;
        };
        if changed.is_empty() {
            return;
        }
        let state = EntityState {
            entity_type: &record.def.entity_type,
            entity_id: id,
            attributes: changed,
        };
        for (&conn, session) in &mut self.sessions {
            if !session.authenticated || !session.subscriptions.contains(id) {
                continue;
            }
            if session.standby {
                session.missed_changes.insert(id.to_owned());
            } else {
                let message = outgoing::entity_change(&state);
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
                let states: Vec<_> = subscribed
                    .map(|record| (record, effective(&self.devices, record)))
                    .collect();
                let states: Vec<_> = states
                    .iter()
                    .map(|(record, attributes)| EntityState {
                        entity_type: &record.def.entity_type,
                        entity_id: &record.def.entity_id,
                        attributes,
                    })
                    .collect();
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
            Ok(R2Event::Disconnect) => session.connected = false,
            Ok(R2Event::Connect) => {
                session.connected = true;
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
                        let attributes = effective(&self.devices, record);
                        send(outgoing::entity_change(&EntityState {
                            entity_type: &record.def.entity_type,
                            entity_id: &id,
                            attributes: &attributes,
                        }));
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
                Effect::Wanted { device, wanted } => json!({ "device": device, "wanted": wanted }),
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
        core.add_entity(entity.def, entity.attributes, None)
            .unwrap()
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
            .add_entity(duplicate.def, duplicate.attributes, None)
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

    // ---- devices -------------------------------------------------------------------------

    use DeviceConnection::{Connected, Connecting, Disconnected, Unreachable};

    /// A core with the Remotes 1 and 2, the device `bridge` with the switches `a` (on) and `b`
    /// (no state), and the switch `solo` (on) without a device. Remote 1 subscribed to all.
    fn core_with_device() -> Core {
        let mut core = core_with(&[1, 2]);
        core.add_device("bridge".into()).unwrap();
        let on = Switch::entity("a", "A").with_attributes(SwitchState::On);
        add_to(&mut core, "bridge", on);
        add_to(&mut core, "bridge", Switch::entity("b", "B"));
        add(
            &mut core,
            Switch::entity("solo", "Solo").with_attributes(SwitchState::On),
        );
        let effects = core.handle(request(1, 50, "subscribe_events", None));
        assert_eq!(
            summary(&effects),
            [
                json!({ "to": 1, "msg": "result", "req_id": 50, "code": 200 }),
                json!({ "device": "bridge", "wanted": true })
            ]
        );
        core
    }

    fn add_to<K: EntityKind>(core: &mut Core, device: &str, entity: Entity<K>) -> Vec<Effect> {
        let device = Some(device.to_owned());
        core.add_entity(entity.def, entity.attributes, device)
            .unwrap()
    }

    fn connection(core: &mut Core, device: &str, connection: DeviceConnection) -> Vec<Effect> {
        let device = device.to_owned();
        core.handle(Input::SetConnection { device, connection })
    }

    /// The states in the `entity_states` response for Remote 1, by entity id.
    fn states(core: &mut Core) -> Value {
        let effects = core.handle(request(1, 60, "get_entity_states", None));
        let states = data(&effects[0]);
        let states = states.as_array().unwrap().iter();
        states
            .map(|s| {
                (
                    s["entity_id"].as_str().unwrap().to_owned(),
                    s["attributes"]["state"].clone(),
                )
            })
            .collect()
    }

    /// The states of the `entity_change` events and the `device_state` events, in order.
    fn state_events(effects: &[Effect]) -> Vec<Value> {
        effects
            .iter()
            .map(|effect| match effect {
                Effect::Send { conn, message } => {
                    let data = message.msg_data.as_ref().unwrap();
                    match message.msg.as_deref() {
                        Some("entity_change") => {
                            json!({ "to": conn, data["entity_id"].as_str().unwrap(): data["attributes"] })
                        }
                        Some("device_state") => json!({ "to": conn, "device_state": data["state"] }),
                        other => panic!("unexpected message {other:?}"),
                    }
                }
                other => panic!("unexpected effect {other:?}"),
            })
            .collect()
    }

    #[test]
    fn device_ids_are_unique_and_entities_need_their_device() {
        let mut core = core(None);
        core.add_device("bridge".into()).unwrap();
        let error = core.add_device("bridge".into()).unwrap_err();
        assert!(matches!(error, Error::DuplicateDevice(id) if id == "bridge"));

        let entity = Switch::entity("a", "A");
        let error = core
            .add_entity(entity.def, entity.attributes, Some("nothing".into()))
            .unwrap_err();
        assert!(matches!(error, Error::UnknownDevice(id) if id == "nothing"));
        assert!(core.entities.is_empty());
    }

    #[test]
    fn removing_a_device_removes_its_entities() {
        let mut core = core_with_device();
        report_types(&mut core, 1, &ALL_TYPES);

        let (entities, effects) = core.remove_device("bridge");
        assert_eq!(entities, ["a", "b"]);
        assert_eq!(
            summary(&effects),
            [
                json!({ "to": 1, "msg": "entity_removed" }),
                json!({ "to": 1, "msg": "entity_removed" })
            ]
        );
        assert_eq!(
            ids(&core.handle(request(1, 4, "get_available_entities", None))),
            ["solo"]
        );
        // Gone: a second removal, a connection, an entity for it.
        assert!(core.remove_device("bridge").1.is_empty());
        assert!(connection(&mut core, "bridge", Unreachable).is_empty());
        let entity = Switch::entity("c", "C");
        assert!(
            core.add_entity(entity.def, entity.attributes, Some("bridge".into()))
                .is_err()
        );
    }

    #[test]
    fn entities_of_a_device_that_cannot_be_used_are_unavailable() {
        for hiding in [Connecting, Unreachable] {
            let mut core = core_with_device();
            let effects = connection(&mut core, "bridge", hiding);
            let effects: Vec<_> = state_events(&effects).into_iter().take(2).collect();
            assert_eq!(
                effects,
                [
                    json!({ "to": 1, "a": { "state": "UNAVAILABLE" } }),
                    json!({ "to": 1, "b": { "state": "UNAVAILABLE" } })
                ]
            );
            assert_eq!(
                states(&mut core),
                json!({ "a": "UNAVAILABLE", "b": "UNAVAILABLE", "solo": "ON" })
            );
        }
    }

    #[test]
    fn updates_of_an_unavailable_entity_are_kept() {
        let mut core = core_with_device();
        connection(&mut core, "bridge", Unreachable);

        // The state is kept and not sent; other attributes are sent.
        assert!(update(&mut core, "a", json!({ "state": "OFF" })).is_empty());
        let effects = update(&mut core, "a", json!({ "state": "OFF", "power": 3 }));
        assert_eq!(
            changes(&effects),
            [json!({ "to": 1, "id": "a", "attributes": { "power": 3 } })]
        );
        assert_eq!(states(&mut core)["a"], "UNAVAILABLE");

        let effects = connection(&mut core, "bridge", Connected);
        assert_eq!(
            state_events(&effects),
            [
                json!({ "to": 1, "a": { "state": "OFF" } }),
                json!({ "to": 1, "b": { "state": "UNKNOWN" } }),
                json!({ "to": 1, "device_state": "CONNECTED" }),
                json!({ "to": 2, "device_state": "CONNECTED" })
            ]
        );
        // `b` never reported a state.
        assert_eq!(
            states(&mut core),
            json!({ "a": "OFF", "b": null, "solo": "ON" })
        );
    }

    #[test]
    fn a_disconnected_device_keeps_the_state_of_its_entities() {
        let mut core = core_with_device();
        let effects = connection(&mut core, "bridge", Connected);
        assert_eq!(state_events(&effects).len(), 2, "only the device state");
        let effects = connection(&mut core, "bridge", Disconnected);
        assert_eq!(
            state_events(&effects),
            [
                json!({ "to": 1, "device_state": "DISCONNECTED" }),
                json!({ "to": 2, "device_state": "DISCONNECTED" })
            ]
        );
        // The same connection again changes nothing.
        assert!(connection(&mut core, "bridge", Disconnected).is_empty());
        assert_eq!(states(&mut core)["a"], "ON");

        // From unavailable to disconnected the entities show their state again.
        connection(&mut core, "bridge", Connecting);
        let effects = connection(&mut core, "bridge", Disconnected);
        assert_eq!(
            state_events(&effects)[0],
            json!({ "to": 1, "a": { "state": "ON" } })
        );
    }

    #[test]
    fn an_entity_added_to_an_unavailable_device_is_unavailable() {
        let mut core = core_with_device();
        connection(&mut core, "bridge", Unreachable);
        let entity = Switch::entity("c", "C").with_attributes(SwitchState::On);
        let effects = add_to(&mut core, "bridge", entity);
        assert_eq!(
            changes(&effects),
            [json!({ "to": 1, "id": "c", "attributes": { "state": "UNAVAILABLE" } })]
        );
    }

    #[test]
    fn changes_missed_in_standby_respect_the_device() {
        let mut core = core_with_device();
        core.handle(event(1, "enter_standby"));
        assert!(
            state_events(&connection(&mut core, "bridge", Unreachable))
                .iter()
                .all(|e| e["to"] == 2)
        );

        let effects = core.handle(event(1, "exit_standby"));
        let entity_changes: Vec<_> = effects
            .iter()
            .filter(|e| matches!(e, Effect::Send { message, .. } if message.msg.as_deref() == Some("entity_change")))
            .map(data)
            .collect();
        assert_eq!(entity_changes.len(), 2);
        assert_eq!(
            entity_changes[0]["attributes"],
            json!({ "state": "UNAVAILABLE" })
        );
    }

    #[test]
    fn the_device_state_follows_the_devices() {
        let mut core = core_with(&[1]);
        core.add_device("x".into()).unwrap();
        core.add_device("y".into()).unwrap();
        let mut set = |device: &str, connection| {
            let effects = connection_of(&mut core, device, connection);
            state_events(&effects)
                .first()
                .map(|e| e["device_state"].clone())
        };

        assert_eq!(set("x", Unreachable), Some(json!("ERROR")));
        assert_eq!(set("y", Connecting), Some(json!("CONNECTING")));
        assert_eq!(set("y", Connected), Some(json!("CONNECTED")));
        // One connected device is enough.
        assert_eq!(set("x", Connecting), None);
        assert_eq!(set("x", Unreachable), None);
        assert_eq!(set("y", Disconnected), Some(json!("ERROR")));
        assert_eq!(set("x", Disconnected), Some(json!("DISCONNECTED")));

        // A state the driver sets itself holds until a device changes.
        let effects = core.handle(Input::SetDeviceState(DeviceState::Connected));
        assert_eq!(
            state_events(&effects),
            [json!({ "to": 1, "device_state": "CONNECTED" })]
        );
        let effects = connection_of(&mut core, "x", Unreachable);
        assert_eq!(
            state_events(&effects),
            [json!({ "to": 1, "device_state": "ERROR" })]
        );

        // Removing the last device that cannot be reached.
        let (_, effects) = core.remove_device("x");
        assert_eq!(
            state_events(&effects),
            [json!({ "to": 1, "device_state": "DISCONNECTED" })]
        );
    }

    fn connection_of(core: &mut Core, device: &str, connection: DeviceConnection) -> Vec<Effect> {
        self::connection(core, device, connection)
    }

    /// The `Wanted` effects among the effects.
    fn wanted(effects: &[Effect]) -> Vec<Value> {
        let wanted = effects
            .iter()
            .filter(|e| matches!(e, Effect::Wanted { .. }));
        summary(
            &wanted
                .map(|e| match e {
                    Effect::Wanted { device, wanted } => Effect::Wanted {
                        device: device.clone(),
                        wanted: *wanted,
                    },
                    _ => unreachable!(),
                })
                .collect::<Vec<_>>(),
        )
    }

    #[test]
    fn a_device_is_wanted_while_an_awake_remote_uses_one_of_its_entities() {
        let mut core = core_with(&[1, 2]);
        core.add_device("x".into()).unwrap();
        core.add_device("y".into()).unwrap();
        add_to(&mut core, "x", Switch::entity("x1", "X1"));
        add_to(&mut core, "y", Switch::entity("y1", "Y1"));
        let x = |wanted: bool| vec![json!({ "device": "x", "wanted": wanted })];
        let ids = |ids: &[&str]| Some(json!({ "entity_ids": ids }));

        // Only the device whose entity is subscribed.
        let effects = core.handle(request(1, 1, "subscribe_events", ids(&["x1"])));
        assert_eq!(wanted(&effects), x(true));
        // A second Remote changes nothing, and the first may then leave.
        assert!(wanted(&core.handle(request(2, 1, "subscribe_events", ids(&["x1"])))).is_empty());
        assert!(wanted(&core.handle(event(1, "enter_standby"))).is_empty());
        assert_eq!(
            wanted(&core.handle(Input::Disconnected { conn: 2 })),
            x(false)
        );

        assert_eq!(wanted(&core.handle(event(1, "exit_standby"))), x(true));
        assert_eq!(wanted(&core.handle(event(1, "disconnect"))), x(false));
        assert_eq!(wanted(&core.handle(event(1, "connect"))), x(true));
        let effects = core.handle(request(1, 2, "unsubscribe_events", ids(&["x1"])));
        assert_eq!(wanted(&effects), x(false));

        // A subscription for an id that is added to a device later.
        core.handle(request(1, 3, "subscribe_events", ids(&["x2"])));
        assert_eq!(
            wanted(&add_to(&mut core, "x", Switch::entity("x2", "X2"))),
            x(true)
        );
        assert_eq!(wanted(&remove(&mut core, "x2")), x(false));

        // The connection of the device does not matter.
        core.handle(request(1, 4, "subscribe_events", ids(&["x1"])));
        assert!(wanted(&connection(&mut core, "x", Unreachable)).is_empty());
    }

    #[test]
    fn a_remote_that_did_not_authenticate_wants_nothing() {
        let mut core = core(Some(TOKEN));
        core.add_device("x".into()).unwrap();
        add_to(&mut core, "x", Switch::entity("x1", "X1"));
        core.handle(Input::Connected {
            conn: 1,
            header_auth: false,
        });
        let effects = core.handle(request(1, 1, "subscribe_events", None));
        assert!(wanted(&effects).is_empty());
    }
}
