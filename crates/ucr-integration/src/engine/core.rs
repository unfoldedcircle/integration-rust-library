//! The state of the driver and how it reacts to what Remotes and the driver do. No I/O.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::str::FromStr;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use bytes::Bytes;
use serde::Deserialize;
use serde_json::{Map, Value};
use tracing::{debug, info, warn};
use uc_api::EntityType;
use uc_api::intg::ws::{DriverRequest, R2Event, R2Request};
use uc_api::intg::{
    AssistantError, AssistantErrorCode, AssistantEvent, AssistantSpeechResponse,
    AssistantSttResponse, AssistantTextResponse, IntegrationSetup, IntgRemoteCommand,
    IntgRemoteFeature, SetupDriver,
};
use uc_api::model::intg::{IntegrationSetupError, RequireUserAction};
use uc_api::ws::WsMessage;

use super::position;
use crate::auth::token_matches;
use crate::device::DeviceConnection;
use crate::entity::{CommandError, ReleaseReason, STATE, UNAVAILABLE, UNKNOWN};
use crate::media::{MediaAnswer, MediaQuery, WireBrowse, WireSearch};
use crate::protocol::entity::{self as wire, EntityDef, EntityState};
use crate::protocol::voice::{Announced, VoiceFrame, VoiceStart};
use crate::protocol::{Incoming, ParseError, outgoing};
use crate::setup::{
    InputValues, Page, SETUP_PAGE_DELAY, SetupError, SetupErrorKind, SetupRequest, UserData,
};
use crate::voice::{AudioConfig, VoiceError, VoiceErrorKind, VoiceReport};
use crate::{DeviceState, DriverMetadata, Error, Text};

/// Identifies a connection for as long as the driver runs.
pub(crate) type ConnId = u64;

/// One device or entity among those that had the same id: a number no other one gets. The
/// handle of a device or entity carries it, so that a handle of a removed one changes nothing
/// of one that was added later with the same id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Instance(pub(crate) u64);

impl Instance {
    /// A number not given before.
    pub(crate) fn next() -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        Self(NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
    }
}

/// WebSocket close code "policy violation".
pub(crate) const CLOSE_POLICY: u16 = 1008;
/// How long a held button stays held without a request of the Remote: the keep-alive limit of
/// press-and-hold.
pub(crate) const HOLD_KEEP_ALIVE: Duration = Duration::from_millis(300);
/// This many malformed messages in a row end a connection.
const MAX_MALFORMED: u8 = 10;
// The message name of the authentication request; not part of the `uc_api` name enums.
const AUTH: &str = "auth";
/// A Remote that lists this entity type understands `entity_available` and `entity_removed`.
const ENTITY_EVENTS_MARKER: &str = "webview";
/// The command that starts a voice session.
const VOICE_START: &str = "voice_start";
/// How long a voice session may take if the Remote does not say.
const VOICE_TIMEOUT: Duration = Duration::from_secs(30);

/// Something that happened.
#[derive(Debug)]
pub(crate) enum Input {
    /// A Remote connected. `header_auth`: it sent the right token in the connection request.
    Connected { conn: ConnId, header_auth: bool },
    /// A Remote sent a well-formed message.
    Message { conn: ConnId, message: Incoming },
    /// A Remote sent a malformed message.
    Invalid { conn: ConnId, error: ParseError },
    /// A Remote sent a binary frame that is not a message of the Integration API.
    InvalidBinary { conn: ConnId },
    /// The connection of a Remote ended.
    Disconnected { conn: ConnId },
    /// The time a Remote has to authenticate is over.
    AuthTimeout { conn: ConnId },
    /// The keep-alive limit of the hold of a lane is over, counted from the request that
    /// started the timer `generation`.
    HoldTimeout { lane: String, generation: u64 },
    /// The driver set its device state.
    SetDeviceState(DeviceState),
    /// The driver removed an entity.
    RemoveEntity { id: String, instance: Instance },
    /// The driver set the connection of a device.
    SetConnection {
        device: String,
        instance: Instance,
        connection: DeviceConnection,
    },
    /// The driver reported attributes of an entity.
    UpdateEntity {
        id: String,
        instance: Instance,
        attributes: Map<String, Value>,
    },
    /// The handler of an entity finished a command of a Remote.
    CommandFinished {
        conn: ConnId,
        req_id: u32,
        result: Result<(), CommandError>,
    },
    /// The setup flow asks the user. `number` counts the pages of the flow; the answer
    /// carries it. `invalid`: what was wrong with the last input.
    SetupPage {
        setup: u64,
        number: u64,
        page: Page,
        invalid: Option<Text>,
    },
    /// The setup flow is still working.
    SetupProgress { setup: u64 },
    /// The setup took longer than the setup timeout.
    SetupTimedOut { setup: u64 },
    /// The setup flow returned.
    SetupFinished {
        setup: u64,
        result: Result<(), SetupError>,
    },
    /// The media browser of an entity answered a request of a Remote.
    MediaFinished {
        conn: ConnId,
        req_id: u32,
        result: Result<MediaAnswer, CommandError>,
    },
    /// A Remote sent a binary frame of a voice session.
    VoiceFrame { conn: ConnId, frame: VoiceFrame },
    /// The handler of a voice session reports something.
    VoiceEvent { session: u64, report: VoiceReport },
    /// More audio arrived than the handler of a voice session took.
    VoiceOverflow { session: u64 },
    /// The handler of a voice session returned.
    VoiceFinished {
        session: u64,
        result: Result<(), VoiceError>,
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
    /// Report [`Input::HoldTimeout`] for the lane after the keep-alive limit.
    StartHoldTimer { lane: String, generation: u64 },
    /// End the hold `hold`: its release goes to the handler, after the `Hold` if that ran.
    EndHold { hold: u64, reason: ReleaseReason },
    /// Tell the driver how a device is used, in one step: whether it is wanted now, if that
    /// changed, and whether a Remote started to use it.
    Use {
        device: String,
        wanted: Option<bool>,
        woken: bool,
    },
    /// Start the setup flow for a setup.
    StartSetup { setup: u64, request: SetupRequest },
    /// Give the setup flow the answer of the user to the page with the number `page`.
    SetupReply {
        setup: u64,
        page: u64,
        data: UserData,
    },
    /// End the setup flow: its setup was aborted.
    AbortSetup { setup: u64 },
    /// Hand a browse or search request to the media browser of an entity, and report
    /// [`Input::MediaFinished`].
    Browse {
        conn: ConnId,
        req_id: u32,
        entity_id: String,
        query: MediaQuery,
    },
    /// Start the voice handler of an entity for a session.
    StartVoice { session: u64, info: VoiceStartInfo },
    /// Give the handler of a voice session audio. `None`: no more audio follows.
    VoiceAudio { session: u64, chunk: Option<Bytes> },
    /// End the handler of a voice session: the session was ended.
    AbortVoice { session: u64 },
    /// Tell the artwork store which artwork entities report now, and which no longer.
    #[cfg(feature = "artwork")]
    Artwork {
        used: Vec<String>,
        unused: Vec<String>,
    },
}

/// What a voice handler is told about its session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct VoiceStartInfo {
    pub(crate) entity_id: String,
    /// The id the Remote gave the session.
    pub(crate) session_id: u32,
    pub(crate) audio: AudioConfig,
    pub(crate) profile_id: Option<String>,
    pub(crate) speech_response: bool,
    /// How long the session may take.
    pub(crate) timeout: Duration,
}

/// A voice session that is running.
#[derive(Debug)]
struct VoiceState {
    /// The Remote that started it.
    conn: ConnId,
    /// The id the Remote gave it, which its binary frames carry.
    session_id: u32,
    entity_id: String,
    audio: AudioConfig,
    /// Whether the Remote was told that the driver is ready.
    ready: bool,
}

/// A command of a Remote for an entity that exists.
#[derive(Debug, PartialEq)]
pub(crate) struct Dispatch {
    pub(crate) conn: ConnId,
    pub(crate) req_id: u32,
    pub(crate) entity_id: String,
    pub(crate) cmd_id: String,
    pub(crate) params: Map<String, Value>,
    /// The start of a hold: the handler gets a `Hold` of the command.
    pub(crate) hold: Option<HoldStart>,
}

/// The start of a hold, in a [`Dispatch`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HoldStart {
    /// The number of the hold, which [`Effect::EndHold`] names.
    pub(crate) id: u64,
    /// The name of the held command.
    pub(crate) command: String,
}

/// The lane of an entity: of its device, or of the entity alone. Commands of a lane run one
/// at a time.
fn lane_of(entity_id: &str, device: Option<&str>) -> String {
    match device {
        Some(device) => format!("device:{device}"),
        None => format!("entity:{entity_id}"),
    }
}

/// A button held on an entity with press-and-hold. A hold owns the lane of its entity: the
/// lane of its device, or of the entity alone.
#[derive(Debug)]
struct Hold {
    id: u64,
    entity_id: String,
    /// The Remote that holds the button.
    conn: ConnId,
    command: String,
    /// The keep-alive timer that counts.
    generation: u64,
}

/// What a Remote reported about itself.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct RemoteInfo {
    pub(crate) api_version: Option<String>,
    /// The version of the core app, such as `0.88.2-bt`.
    pub(crate) core_version: Option<String>,
    /// The version of the firmware, such as `2.15.0`.
    pub(crate) os_version: Option<String>,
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
    /// The devices the Remote uses, as of the last look.
    using: BTreeSet<String>,
    /// Whether the Remote sent `connect` in this session. A Remote sends its first one right
    /// after it subscribed at the start of the session: that is no new use of its devices.
    connect_seen: bool,
    /// Whether the Remote requested the entity states in this session. Until then a new
    /// subscription sends no states: the response will carry them.
    read_states: bool,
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
            using: BTreeSet::new(),
            connect_seen: false,
            read_states: false,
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
    /// Which entity of this id it is: a handle of a removed one has another.
    instance: Instance,
    def: EntityDef,
    /// The latest value of every attribute the driver reported.
    attributes: Map<String, Value>,
    /// The device the entity belongs to.
    device: Option<String>,
    /// Whether the entity is a voice assistant with a voice handler.
    voice: bool,
    /// Whether the entity is a media player with a media browser.
    browser: bool,
}

/// A device of the driver.
#[derive(Debug)]
struct DeviceRecord {
    /// Which device of this id it is: a handle of a removed one has another.
    instance: Instance,
    connection: DeviceConnection,
    /// Whether Remotes see the entities as unavailable, see
    /// [`DeviceConnection::hides_entities`].
    hidden: bool,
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
    if device.is_some_and(|device| device.hidden) {
        attributes.insert(STATE.to_owned(), UNAVAILABLE.into());
    }
    attributes
}

/// The names of the artwork an entity reports.
#[cfg(feature = "artwork")]
fn artwork(attributes: &Map<String, Value>) -> BTreeSet<String> {
    crate::artwork::names_in(attributes)
        .map(str::to_owned)
        .collect()
}

/// Tells the artwork store what changed between the artwork an entity reported and what it
/// reports now.
#[cfg(feature = "artwork")]
fn track_artwork(before: BTreeSet<String>, after: BTreeSet<String>, effects: &mut Vec<Effect>) {
    if before != after {
        let used = after.difference(&before).cloned().collect();
        let unused = before.difference(&after).cloned().collect();
        effects.push(Effect::Artwork { used, unused });
    }
}

/// Adds the value of a sensor to a change of its unit: a Remote takes a unit only with a value.
fn keep_sensor_value(
    entity_type: &str,
    changed: &mut Map<String, Value>,
    attributes: &Map<String, Value>,
) {
    if entity_type != "sensor" || !changed.contains_key("unit") || changed.contains_key("value") {
        return;
    }
    if let Some(value) = attributes.get("value") {
        changed.insert("value".to_owned(), value.clone());
    }
}

/// The setup that is running.
#[derive(Debug)]
struct Setup {
    /// Tells this setup from the ones before, whose flows may still send inputs.
    id: u64,
    /// The Remote that started it.
    conn: ConnId,
    /// The kind of page the user is looking at, if any.
    waiting: Option<Waiting>,
    /// The number of the page the flow showed last.
    shown: u64,
    /// The request, until the flow of the setup before has ended and this one's flow starts.
    pending: Option<SetupRequest>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Waiting {
    Input,
    Confirmation,
}

/// The state of the driver.
pub(crate) struct Core {
    metadata: Arc<DriverMetadata>,
    token: Option<String>,
    /// Whether the driver has a setup flow.
    has_setup_flow: bool,
    setup: Option<Setup>,
    last_setup_id: u64,
    /// The setup whose flow runs: started and not reported as finished. It can be a setup
    /// that was aborted, whose flow has not returned yet.
    flow_running: Option<u64>,
    device_state: DeviceState,
    // All ordered, so that effects come in a defined order.
    sessions: BTreeMap<ConnId, Session>,
    entities: BTreeMap<String, EntityRecord>,
    devices: BTreeMap<String, DeviceRecord>,
    /// The voice sessions that are running, by their id in the library.
    voice: BTreeMap<u64, VoiceState>,
    last_voice_id: u64,
    /// The held buttons, by lane.
    holds: BTreeMap<String, Hold>,
    /// The last number of a hold or of a keep-alive timer.
    last_hold_id: u64,
    /// The time, as far as the core knows it.
    now: SystemTime,
}

impl Core {
    pub(crate) fn new(metadata: Arc<DriverMetadata>, token: Option<String>) -> Self {
        Self {
            metadata,
            token,
            has_setup_flow: false,
            setup: None,
            last_setup_id: 0,
            flow_running: None,
            // A driver that runs can be talked to. Only the driver changes it.
            device_state: DeviceState::Connected,
            sessions: BTreeMap::new(),
            entities: BTreeMap::new(),
            devices: BTreeMap::new(),
            voice: BTreeMap::new(),
            last_voice_id: 0,
            holds: BTreeMap::new(),
            last_hold_id: 0,
            now: SystemTime::now(),
        }
    }

    /// Tells the core that the driver has a setup flow.
    pub(crate) fn with_setup_flow(mut self) -> Self {
        self.has_setup_flow = true;
        self
    }

    /// Tells the core the time of the input it handles next. Other than at its start, it
    /// reads no clock itself.
    pub(crate) fn set_now(&mut self, now: SystemTime) {
        self.now = now;
    }

    /// Adds a device. It is disconnected and has no entities.
    pub(crate) fn add_device(&mut self, id: String, instance: Instance) -> Result<(), Error> {
        if self.devices.contains_key(&id) {
            return Err(Error::DuplicateDevice(id));
        }
        let device = DeviceRecord {
            instance,
            connection: DeviceConnection::Disconnected,
            hidden: false,
            entities: BTreeSet::new(),
            wanted: false,
        };
        self.devices.insert(id, device);
        Ok(())
    }

    /// Whether `id` is the device `instance`, and not another one with the same id.
    pub(crate) fn has_device(&self, id: &str, instance: Instance) -> bool {
        self.devices.get(id).is_some_and(|d| d.instance == instance)
    }

    /// Whether `id` is the entity `instance`, and not another one with the same id.
    pub(crate) fn has_entity(&self, id: &str, instance: Instance) -> bool {
        self.entities
            .get(id)
            .is_some_and(|e| e.instance == instance)
    }

    /// Removes the device `instance` with its entities. Returns the ids of the entities.
    pub(crate) fn remove_device(
        &mut self,
        id: &str,
        instance: Instance,
    ) -> (Vec<String>, Vec<Effect>) {
        let mut effects = Vec::new();
        if !self.has_device(id, instance) {
            return (Vec::new(), effects);
        }
        let Some(device) = self.devices.remove(id) else {
            return (Vec::new(), effects);
        };
        for entity in &device.entities {
            self.remove_entity(entity, &mut effects);
        }
        for session in self.sessions.values_mut() {
            session.using.remove(id);
        }
        (device.entities.into_iter().collect(), effects)
    }

    /// Adds the entity `instance` with its first attributes, to the device `device` or on its
    /// own. `voice`: it is a voice assistant with a voice handler.
    pub(crate) fn add_entity(
        &mut self,
        def: EntityDef,
        attributes: Map<String, Value>,
        instance: Instance,
        device: Option<(String, Instance)>,
        voice: bool,
    ) -> Result<Vec<Effect>, Error> {
        if self.entities.contains_key(&def.entity_id) {
            return Err(Error::DuplicateEntity(def.entity_id));
        }
        let id = def.entity_id.clone();
        let entity_type = def.entity_type.clone();
        let device = match device {
            Some((device, of)) => {
                // Also refused: a device of the same id that was added after this one was
                // removed.
                let record = self.devices.get_mut(&device).filter(|d| d.instance == of);
                let Some(record) = record else {
                    return Err(Error::UnknownDevice(device));
                };
                record.entities.insert(id.clone());
                Some(device)
            }
            None => None,
        };
        let mut attributes = attributes;
        position::stamp(&entity_type, &mut attributes, &Map::new(), self.now);
        let record = EntityRecord {
            instance,
            def,
            attributes,
            device,
            voice,
            browser: false,
        };
        self.entities.insert(id.clone(), record);

        let mut effects = Vec::new();
        #[cfg(feature = "artwork")]
        track_artwork(
            BTreeSet::new(),
            artwork(&self.entities[&id].attributes),
            &mut effects,
        );
        self.announce(&id, &entity_type, &mut effects);
        // A Remote that subscribed to the id has the entity configured and no state for it.
        let attributes = effective(&self.devices, &self.entities[&id]);
        self.send_change(&id, &attributes, &mut effects);
        self.refresh_wanted(&mut effects);
        Ok(effects)
    }

    /// Notes that an entity has a media browser.
    pub(crate) fn set_browsable(&mut self, entity_id: &str) {
        if let Some(record) = self.entities.get_mut(entity_id) {
            record.browser = true;
        }
    }

    /// Replaces the definition of the entity `instance`. Its attributes are kept.
    pub(crate) fn redefine_entity(
        &mut self,
        def: EntityDef,
        instance: Instance,
    ) -> Result<Vec<Effect>, Error> {
        let record = self.entities.get_mut(&def.entity_id);
        let Some(record) = record.filter(|e| e.instance == instance) else {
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
                        self.request(conn, id, &msg, data, &mut effects);
                    }
                    Incoming::Response { req_id, data, .. } => self.response(conn, req_id, data),
                    Incoming::Event { msg, .. } => self.event(conn, &msg, &mut effects),
                }
            }
            Input::Invalid { conn, error } => self.malformed(conn, Some(&error), &mut effects),
            Input::InvalidBinary { conn } => self.malformed(conn, None, &mut effects),
            Input::Disconnected { conn } => {
                self.sessions.remove(&conn);
                self.end_holds_of(conn, &mut effects);
                self.abort_setup_of(conn, &mut effects);
                // The voice sessions of the Remote end with it.
                let ended = self.voice.iter().filter(|(_, voice)| voice.conn == conn);
                let ended: Vec<u64> = ended.map(|(&session, _)| session).collect();
                for session in ended {
                    self.voice.remove(&session);
                    effects.push(Effect::AbortVoice { session });
                }
            }
            Input::HoldTimeout { lane, generation } => {
                if self
                    .holds
                    .get(&lane)
                    .is_some_and(|h| h.generation == generation)
                {
                    self.end_hold(&lane, ReleaseReason::KeepAliveTimeout, &mut effects);
                }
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
            Input::RemoveEntity { id, instance } => {
                if self.has_entity(&id, instance) {
                    self.remove_entity(&id, &mut effects);
                }
            }
            Input::SetConnection {
                device,
                instance,
                connection,
            } => {
                if self.has_device(&device, instance) {
                    self.set_connection(&device, connection, &mut effects);
                }
            }
            Input::UpdateEntity {
                id,
                instance,
                mut attributes,
            } => {
                let record = self.entities.get_mut(&id);
                let Some(record) = record.filter(|e| e.instance == instance) else {
                    return effects;
                };
                let entity_type = &record.def.entity_type;
                position::stamp(entity_type, &mut attributes, &record.attributes, self.now);
                let mut changed: Map<String, Value> = attributes
                    .into_iter()
                    .filter(|(name, value)| record.attributes.get(name) != Some(value))
                    .collect();
                #[cfg(feature = "artwork")]
                let before = artwork(&record.attributes);
                record.attributes.extend(changed.clone());
                #[cfg(feature = "artwork")]
                track_artwork(before, artwork(&record.attributes), &mut effects);
                position::keep_pair(entity_type, &mut changed, &record.attributes);
                keep_sensor_value(entity_type, &mut changed, &record.attributes);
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
            Input::SetupPage {
                setup,
                number,
                page,
                invalid,
            } => self.setup_page(setup, number, page, invalid, &mut effects),
            Input::SetupProgress { setup } => {
                // While a page is shown, the user is at work, not the driver.
                if let Some(current) = self.setup.as_ref().filter(|s| s.id == setup)
                    && current.waiting.is_none()
                {
                    let conn = current.conn;
                    let message = outgoing::setup_progress();
                    effects.push(Effect::Send { conn, message });
                }
                return effects;
            }
            Input::SetupTimedOut { setup } => {
                if let Some(current) = self.setup.take_if(|current| current.id == setup) {
                    let conn = current.conn;
                    info!(conn, "setup timed out");
                    let error = Some((IntegrationSetupError::Timeout, None));
                    let message = outgoing::setup_stop(error);
                    effects.push(Effect::Send { conn, message });
                    effects.push(Effect::AbortSetup { setup });
                }
                return effects;
            }
            Input::SetupFinished { setup, result } => {
                self.setup_finished(setup, result, &mut effects);
            }
            Input::MediaFinished {
                conn,
                req_id,
                result,
            } => {
                if self.sessions.contains_key(&conn) {
                    let message = match result {
                        Ok(answer) => outgoing::media(req_id, answer),
                        Err(e) => outgoing::error(req_id, e.status(), e.code(), &e.to_string()),
                    };
                    effects.push(Effect::Send { conn, message });
                }
                return effects;
            }
            Input::VoiceFrame { conn, frame } => {
                // A well-formed message, as a text one: malformed ones are no longer in a row.
                if let Some(session) = self.sessions.get_mut(&conn) {
                    session.malformed = 0;
                }
                self.voice_frame(conn, frame, &mut effects);
                return effects;
            }
            Input::VoiceEvent { session, report } => {
                self.voice_report(session, report, &mut effects);
                return effects;
            }
            Input::VoiceOverflow { session } => {
                let error = VoiceError::unexpected("the audio was not read fast enough");
                self.end_voice(session, Err(error), &mut effects);
                effects.push(Effect::AbortVoice { session });
                return effects;
            }
            Input::VoiceFinished { session, result } => {
                self.end_voice(session, result, &mut effects);
                return effects;
            }
        }
        // Everything but the two frequent inputs above can change whether a device is wanted.
        self.refresh_wanted(&mut effects);
        effects
    }

    /// Whether the Remote reported at least the given version of the API. A Remote that did
    /// not report a version counts as older.
    fn api_at_least(&self, conn: ConnId, major: u32, minor: u32) -> bool {
        let version = self.sessions.get(&conn);
        let version = version.and_then(|session| session.remote.api_version.as_deref());
        let mut parts = version
            .unwrap_or("0.0")
            .split('.')
            .map(|part| part.parse::<u32>());
        match (parts.next(), parts.next()) {
            (Some(Ok(reported_major)), Some(Ok(reported_minor))) => {
                (reported_major, reported_minor) >= (major, minor)
            }
            _ => false,
        }
    }

    /// How long the flow waits after an answer of the user before it sends the next page or the
    /// result.
    ///
    /// The web configurator before core 0.88.2 and firmware 2.15.0 can miss a page that
    /// follows an answer at once. A Remote that did not report its versions counts as older.
    fn setup_page_delay(&self, conn: ConnId) -> Duration {
        let remote = self.sessions.get(&conn).map(|session| &session.remote);
        let core = remote.and_then(|remote| remote.core_version.as_deref());
        let os = remote.and_then(|remote| remote.os_version.as_deref());
        if release_at_least(core, [0, 88, 2]) || release_at_least(os, [2, 15, 0]) {
            Duration::ZERO
        } else {
            SETUP_PAGE_DELAY
        }
    }

    /// Ends the setup of a Remote, if one is running: the user aborted it or the Remote is
    /// gone. Nothing more is sent for it.
    fn abort_setup_of(&mut self, conn: ConnId, effects: &mut Vec<Effect>) {
        if let Some(setup) = self.setup.take_if(|setup| setup.conn == conn) {
            info!(conn, "setup aborted");
            // A setup still waiting for the flow before it has no flow to end.
            if setup.pending.is_none() {
                effects.push(Effect::AbortSetup { setup: setup.id });
            }
        }
    }

    /// Starts the flow of the current setup, if it waits and no other flow runs.
    fn start_pending_flow(&mut self, effects: &mut Vec<Effect>) {
        if self.flow_running.is_some() {
            return;
        }
        if let Some(current) = &mut self.setup
            && let Some(request) = current.pending.take()
        {
            self.flow_running = Some(current.id);
            effects.push(Effect::StartSetup {
                setup: current.id,
                request,
            });
        }
    }

    fn setup_request(
        &mut self,
        conn: ConnId,
        id: u32,
        request: R2Request,
        data: Option<Value>,
        effects: &mut Vec<Effect>,
    ) {
        let send = |effects: &mut Vec<Effect>, message| {
            effects.push(Effect::Send { conn, message });
        };
        if request == R2Request::SetupDriver {
            let Some(request) = wire::data::<SetupDriver>(data) else {
                return send(
                    effects,
                    outgoing::error(id, 400, "BAD_REQUEST", "invalid msg_data"),
                );
            };
            if !self.has_setup_flow {
                // Nothing to ask: the driver is set up.
                send(effects, outgoing::ok(id));
                return send(effects, outgoing::setup_stop(None));
            }
            if self.setup.as_ref().is_some_and(|setup| setup.conn != conn) {
                let busy = outgoing::error(id, 503, "SERVICE_UNAVAILABLE", "a setup is running");
                return send(effects, busy);
            }
            // The Remote starts over.
            self.abort_setup_of(conn, effects);

            self.last_setup_id += 1;
            let setup = self.last_setup_id;
            self.setup = Some(Setup {
                id: setup,
                conn,
                waiting: None,
                shown: 0,
                pending: None,
            });
            let language = self
                .sessions
                .get(&conn)
                .and_then(|s| s.remote.language.clone());
            let request = SetupRequest {
                reconfigure: request.reconfigure.unwrap_or(false),
                values: InputValues::new(request.setup_data),
                language: request.language.or(language),
                page_delay: self.setup_page_delay(conn),
            };
            info!(conn, reconfigure = request.reconfigure, "setup started");
            send(effects, outgoing::ok(id));
            send(effects, outgoing::setup_progress());
            // The flow starts when the one before has ended: an aborted flow can still run.
            if let Some(current) = &mut self.setup {
                current.pending = Some(request);
            }
            self.start_pending_flow(effects);
        } else {
            // `set_driver_user_data`: accepted while the Remote's setup shows a page of the
            // kind the data is for.
            let waiting = self.setup.as_mut().filter(|setup| setup.conn == conn);
            let data = match (wire::data::<IntegrationSetup>(data), waiting) {
                (Some(IntegrationSetup::InputValues(values)), Some(setup))
                    if setup.waiting == Some(Waiting::Input) =>
                {
                    Some((setup, UserData::Input(InputValues::new(values))))
                }
                (Some(IntegrationSetup::Confirm(confirm)), Some(setup))
                    if setup.waiting == Some(Waiting::Confirmation) =>
                {
                    Some((setup, UserData::Confirm(confirm)))
                }
                _ => None,
            };
            let Some((setup, data)) = data else {
                let unexpected = "no setup is waiting for this data";
                return send(effects, outgoing::error(id, 400, "BAD_REQUEST", unexpected));
            };
            setup.waiting = None;
            let (setup, page) = (setup.id, setup.shown);
            send(effects, outgoing::ok(id));
            effects.push(Effect::SetupReply { setup, page, data });
        }
    }

    /// Shows the user a page of the setup flow.
    fn setup_page(
        &mut self,
        setup: u64,
        number: u64,
        page: Page,
        invalid: Option<Text>,
        effects: &mut Vec<Effect>,
    ) {
        let Some(conn) = self
            .setup
            .as_ref()
            .filter(|s| s.id == setup)
            .map(|s| s.conn)
        else {
            return;
        };
        // Only a Remote with API 0.19 or newer can show a page with an error.
        let modern = self.api_at_least(conn, 0, 19);
        let (waiting, page, invalid) = match (page, invalid) {
            (Page::Input(form), Some(message)) if !modern => {
                let page = form.with_message(message).to_wire();
                (Waiting::Input, RequireUserAction::Input(page), None)
            }
            (Page::Input(form), invalid) => {
                let page = RequireUserAction::Input(form.to_wire());
                (Waiting::Input, page, invalid)
            }
            (Page::Confirmation(confirmation), Some(message)) if !modern => {
                let page = confirmation.with_message(message).to_wire();
                let page = RequireUserAction::Confirmation(page);
                (Waiting::Confirmation, page, None)
            }
            (Page::Confirmation(confirmation), invalid) => {
                let page = RequireUserAction::Confirmation(confirmation.to_wire());
                (Waiting::Confirmation, page, invalid)
            }
        };
        if let Some(current) = &mut self.setup {
            current.waiting = Some(waiting);
            current.shown = number;
        }
        let invalid = invalid.map(|message| message.to_map());
        let message = outgoing::setup_page(page, invalid);
        effects.push(Effect::Send { conn, message });
    }

    /// Ends the setup with the result of its flow.
    fn setup_finished(
        &mut self,
        setup: u64,
        result: Result<(), SetupError>,
        effects: &mut Vec<Effect>,
    ) {
        if self.flow_running == Some(setup) {
            self.flow_running = None;
        }
        let Some(current) = self.setup.take_if(|current| current.id == setup) else {
            // An aborted flow has ended: the setup after it can start.
            return self.start_pending_flow(effects);
        };
        let conn = current.conn;
        let modern = self.api_at_least(conn, 0, 19);
        let error = result.err().map(|error| {
            info!(conn, %error, "setup failed");
            // A Remote before API 0.19 drops a message with a code it does not know.
            let code = match error.kind() {
                SetupErrorKind::NotFound => IntegrationSetupError::NotFound,
                SetupErrorKind::ConnectionRefused => IntegrationSetupError::ConnectionRefused,
                SetupErrorKind::AuthorizationError => IntegrationSetupError::AuthorizationError,
                SetupErrorKind::Timeout => IntegrationSetupError::Timeout,
                SetupErrorKind::InvalidInput if modern => IntegrationSetupError::InvalidInput,
                SetupErrorKind::AlreadyConfigured if modern => {
                    IntegrationSetupError::AlreadyConfigured
                }
                SetupErrorKind::NotSupported if modern => IntegrationSetupError::NotSupported,
                // `ABORTED` is for the Remote to set.
                _ => IntegrationSetupError::Other,
            };
            (code, error.message().map(Text::to_map))
        });
        if error.is_none() {
            info!(conn, "setup completed");
        }
        let message = outgoing::setup_stop(error);
        effects.push(Effect::Send { conn, message });
    }

    /// Starts a voice session: the Remote sent `voice_start` for a voice assistant.
    fn voice_start(
        &mut self,
        conn: ConnId,
        id: u32,
        entity_id: String,
        cmd_id: &str,
        params: &Map<String, Value>,
        effects: &mut Vec<Effect>,
    ) {
        let mut send = |message| effects.push(Effect::Send { conn, message });
        if cmd_id != VOICE_START {
            let unknown = CommandError::unknown_command(cmd_id).to_string();
            return send(outgoing::error(id, 501, "NOT_IMPLEMENTED", &unknown));
        }
        let bad_request = || {
            let invalid = "invalid voice_start parameters";
            outgoing::error(id, 400, "BAD_REQUEST", invalid)
        };
        let Ok(start) = VoiceStart::deserialize(Value::Object(params.clone())) else {
            return send(bad_request());
        };
        let Some(audio) = start.audio() else {
            return send(bad_request());
        };
        let running = self
            .voice
            .iter()
            .find(|(_, voice)| voice.entity_id == entity_id);
        if let Some((&old, voice)) = running {
            if voice.conn != conn {
                let busy = "a voice session is running";
                return send(outgoing::error(id, 503, "SERVICE_UNAVAILABLE", busy));
            }
            // The Remote should not start a session while one runs, but it may: it has given
            // the old one up. That one ends without events, as with a disconnect.
            warn!(
                conn,
                session = old,
                "a new voice session replaces the running one"
            );
            self.voice.remove(&old);
            effects.push(Effect::AbortVoice { session: old });
        }
        let mut send = |message| effects.push(Effect::Send { conn, message });

        self.last_voice_id += 1;
        let session = self.last_voice_id;
        self.voice.insert(
            session,
            VoiceState {
                conn,
                session_id: start.session_id,
                entity_id: entity_id.clone(),
                audio,
                ready: false,
            },
        );
        let info = VoiceStartInfo {
            entity_id,
            session_id: start.session_id,
            audio,
            profile_id: start.profile_id,
            speech_response: start.speech_response.unwrap_or(false),
            timeout: start.timeout.map_or(VOICE_TIMEOUT, Duration::from_secs),
        };
        debug!(
            conn,
            session,
            entity = info.entity_id,
            "voice session started"
        );
        // The Remote waits at most 2 seconds for this answer, so it does not wait for the
        // handler.
        send(outgoing::ok(id));
        effects.push(Effect::StartVoice { session, info });
    }

    /// A binary frame of a Remote. It belongs to the session the Remote started with the id
    /// in the frame; a frame for no session is ignored.
    fn voice_frame(&mut self, conn: ConnId, frame: VoiceFrame, effects: &mut Vec<Effect>) {
        let session_id = match &frame {
            VoiceFrame::Begin { session_id, .. }
            | VoiceFrame::Data { session_id, .. }
            | VoiceFrame::End { session_id } => *session_id,
        };
        let running =
            |(_, voice): &(&u64, &VoiceState)| voice.conn == conn && voice.session_id == session_id;
        let Some((&session, voice)) = self.voice.iter().find(running) else {
            debug!(conn, session_id, "voice frame for no session");
            return;
        };
        match frame {
            VoiceFrame::Begin { audio, .. } => {
                let expected = match audio {
                    Announced::Nothing => true,
                    Announced::Format(announced) => announced == voice.audio,
                    Announced::Unknown => false,
                };
                if !expected {
                    let error =
                        VoiceError::invalid_audio("the audio format is not the announced one");
                    self.end_voice(session, Err(error), effects);
                    effects.push(Effect::AbortVoice { session });
                }
            }
            VoiceFrame::Data { samples, .. } => {
                let chunk = Some(samples);
                effects.push(Effect::VoiceAudio { session, chunk });
            }
            VoiceFrame::End { .. } => {
                let chunk = None;
                effects.push(Effect::VoiceAudio { session, chunk });
            }
        }
    }

    /// Tells the Remote of a voice session what its handler reports.
    fn voice_report(&mut self, session: u64, report: VoiceReport, effects: &mut Vec<Effect>) {
        let Some(voice) = self.voice.get_mut(&session) else {
            return;
        };
        let (entity_id, session_id) = (voice.entity_id.clone(), voice.session_id);
        let event = match report {
            VoiceReport::Ready => {
                if std::mem::replace(&mut voice.ready, true) {
                    return;
                }
                AssistantEvent::Ready {
                    entity_id,
                    session_id,
                }
            }
            VoiceReport::Transcript(text) => AssistantEvent::SttResponse {
                entity_id,
                session_id,
                data: AssistantSttResponse::new(text),
            },
            VoiceReport::Text { success, text } => AssistantEvent::TextResponse {
                entity_id,
                session_id,
                data: AssistantTextResponse::new(success, text),
            },
            VoiceReport::Speech { url, mime_type } => AssistantEvent::SpeechResponse {
                entity_id,
                session_id,
                data: AssistantSpeechResponse::new(url, mime_type),
            },
        };
        let conn = voice.conn;
        let message = outgoing::assistant_event(&event);
        effects.push(Effect::Send { conn, message });
    }

    /// Ends a voice session and tells its Remote how it ended.
    fn end_voice(
        &mut self,
        session: u64,
        result: Result<(), VoiceError>,
        effects: &mut Vec<Effect>,
    ) {
        let Some(voice) = self.voice.remove(&session) else {
            return;
        };
        let (conn, entity_id, session_id) = (voice.conn, voice.entity_id, voice.session_id);
        let event = match result {
            Ok(()) => AssistantEvent::Finished {
                entity_id,
                session_id,
            },
            Err(error) => {
                debug!(conn, session, %error, "voice session failed");
                let code = match error.kind() {
                    VoiceErrorKind::ServiceUnavailable => AssistantErrorCode::ServiceUnavailable,
                    VoiceErrorKind::InvalidAudio => AssistantErrorCode::InvalidAudio,
                    VoiceErrorKind::NoTextRecognized => AssistantErrorCode::NoTextRecognized,
                    VoiceErrorKind::IntentFailed => AssistantErrorCode::IntentFailed,
                    VoiceErrorKind::TtsFailed => AssistantErrorCode::TtsFailed,
                    VoiceErrorKind::Timeout => AssistantErrorCode::Timeout,
                    VoiceErrorKind::Unexpected | VoiceErrorKind::Aborted => {
                        AssistantErrorCode::UnexpectedError
                    }
                };
                AssistantEvent::Error {
                    entity_id,
                    session_id,
                    data: AssistantError::new(code, error.message()),
                }
            }
        };
        let message = outgoing::assistant_event(&event);
        effects.push(Effect::Send { conn, message });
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
        let hidden = connection.hides_entities(device.hidden);
        if std::mem::replace(&mut device.hidden, hidden) != hidden {
            // The entities become unavailable, or show their state again.
            for entity in device.entities.clone() {
                let attributes = effective(&self.devices, &self.entities[&entity]);
                let state = attributes.get(STATE).cloned().unwrap_or(UNKNOWN.into());
                let state = Map::from_iter([(STATE.to_owned(), state)]);
                self.send_change(&entity, &state, effects);
            }
        }
    }

    fn remove_entity(&mut self, id: &str, effects: &mut Vec<Effect>) {
        let Some(record) = self.entities.remove(id) else {
            return;
        };
        let lane = lane_of(id, record.device.as_deref());
        if self
            .holds
            .get(&lane)
            .is_some_and(|hold| hold.entity_id == id)
        {
            self.end_hold(&lane, ReleaseReason::Removed, effects);
        }
        #[cfg(feature = "artwork")]
        track_artwork(artwork(&record.attributes), BTreeSet::new(), effects);
        if let Some(device) = record.device.and_then(|d| self.devices.get_mut(&d)) {
            device.entities.remove(id);
        }
        for session in self.sessions.values_mut() {
            session.missed_changes.remove(id);
        }
        self.announce(id, &record.def.entity_type, effects);
    }

    /// Tells the driver for which devices it changed whether a Remote uses them, and which
    /// devices a Remote started to use.
    fn refresh_wanted(&mut self, effects: &mut Vec<Effect>) {
        for (id, device) in &mut self.devices {
            let mut wanted = false;
            let mut woken = false;
            for session in self.sessions.values_mut() {
                let mut entities = device.entities.iter();
                let uses =
                    session.uses_entities() && entities.any(|e| session.subscriptions.contains(e));
                if !uses {
                    session.using.remove(id);
                } else if !session.using.contains(id) {
                    session.using.insert(id.clone());
                    woken = true;
                }
                wanted |= uses;
            }
            let changed = wanted != device.wanted;
            device.wanted = wanted;
            if changed || woken {
                effects.push(Effect::Use {
                    device: id.clone(),
                    wanted: changed.then_some(wanted),
                    woken,
                });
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
        if device.is_some_and(|device| device.hidden) {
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
            if !session.authenticated
                || !session.subscriptions.contains(id)
                || !session.supports(&record.def.entity_type)
            {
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
        data: Option<Value>,
        effects: &mut Vec<Effect>,
    ) {
        // A Remote should not send requests in standby. If it does, it is awake: a safety net
        // for a missing `exit_standby`, logged to see how often it happens.
        if let Some(session) = self.sessions.get_mut(&conn)
            && msg != AUTH
            && session.authenticated
            && session.standby
        {
            warn!(conn, msg, "a request in standby ends the standby");
            if msg == R2Request::GetEntityStates.as_ref() {
                // The response contains what the Remote missed.
                session.missed_changes.clear();
            }
            self.end_standby(conn, effects);
        }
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
            let given = data
                .as_ref()
                .and_then(|d| d.get("token"))
                .and_then(Value::as_str);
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

        let request = R2Request::from_str(msg);
        if let Ok(request @ (R2Request::SetupDriver | R2Request::SetDriverUserData)) = request {
            return self.setup_request(conn, id, request, data, effects);
        }
        match request {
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
                    // The Remote has no state yet for what it subscribes to now. Before it
                    // read the entity states, the response brings them: sending them here as
                    // well doubles the messages at the start of a session.
                    let new: Vec<_> = if !session.read_states {
                        Vec::new()
                    } else if request.entity_ids.is_empty() {
                        let entities = self.entities.values();
                        entities
                            .filter(|r| !session.subscriptions.contains(&r.def.entity_id))
                            .collect()
                    } else {
                        let ids = request.entity_ids.iter();
                        let ids = ids.filter(|id| !session.subscriptions.contains(id));
                        let mut new: Vec<_> = ids.filter_map(|id| self.entities.get(id)).collect();
                        new.sort_unstable_by(|a, b| a.def.entity_id.cmp(&b.def.entity_id));
                        new.dedup_by(|a, b| a.def.entity_id == b.def.entity_id);
                        new
                    };
                    session.subscriptions.subscribe(request.entity_ids);
                    send(outgoing::ok(id));
                    for record in new {
                        if !session.supports(&record.def.entity_type) {
                            continue;
                        }
                        let mut attributes = effective(&self.devices, record);
                        // An entity without a state yet is unknown: the Remote may still show
                        // it as unavailable from an earlier subscription.
                        attributes.entry(STATE).or_insert(UNKNOWN.into());
                        {
                            send(outgoing::entity_change(&EntityState {
                                entity_type: &record.def.entity_type,
                                entity_id: &record.def.entity_id,
                                attributes: &attributes,
                            }));
                        }
                    }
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
                let subscribed = subscribed.filter(|r| {
                    session.subscriptions.contains(&r.def.entity_id)
                        && session.supports(&r.def.entity_type)
                });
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
                session.read_states = true;
                send(outgoing::entity_states(id, &states));
            }
            Ok(R2Request::EntityCommand) => {
                let Some(command) = wire::data::<wire::EntityCommand>(data) else {
                    return send(bad_request());
                };
                let Some(record) = self.entities.get(&command.entity_id) else {
                    debug!(
                        conn,
                        entity = command.entity_id,
                        "command for an unknown entity"
                    );
                    return send(outgoing::error(id, 404, "NOT_FOUND", "unknown entity"));
                };
                if record.voice {
                    let params = command.params.unwrap_or_default();
                    let (entity, cmd_id) = (command.entity_id, command.cmd_id);
                    return self.voice_start(conn, id, entity, &cmd_id, &params, effects);
                }
                let lane = lane_of(&command.entity_id, record.device.as_deref());
                let press_and_hold = record.def.entity_type == EntityType::Remote.as_ref()
                    && (record.def.features.iter())
                        .any(|feature| feature == IntgRemoteFeature::StopSend.as_ref());
                let params = command.params.clone().unwrap_or_default();
                if press_and_hold
                    && self.press_and_hold(conn, id, &lane, &command, &params, effects)
                {
                    return;
                }
                // A hold owns its lane: any other command ends it first.
                self.end_hold(&lane, ReleaseReason::Replaced, effects);
                effects.push(Effect::Dispatch(Dispatch {
                    conn,
                    req_id: id,
                    entity_id: command.entity_id,
                    cmd_id: command.cmd_id,
                    params,
                    hold: None,
                }));
            }
            Ok(request @ (R2Request::BrowseMedia | R2Request::SearchMedia)) => {
                // The entity, and the request for its browser if the data is valid.
                let query = if request == R2Request::BrowseMedia {
                    wire::data::<WireBrowse>(data).map(|browse| {
                        let entity_id = browse.entity_id.clone();
                        (entity_id, browse.into_request().map(MediaQuery::Browse))
                    })
                } else {
                    wire::data::<WireSearch>(data).map(|search| {
                        let entity_id = search.entity_id.clone();
                        (entity_id, search.into_request().map(MediaQuery::Search))
                    })
                };
                let Some((entity_id, query)) = query else {
                    return send(bad_request());
                };
                let Some(record) = self.entities.get(&entity_id) else {
                    return send(outgoing::error(id, 404, "NOT_FOUND", "unknown entity"));
                };
                if !record.browser {
                    let unsupported = "the entity has no media browser";
                    return send(outgoing::error(id, 501, "NOT_IMPLEMENTED", unsupported));
                }
                let Some(query) = query else {
                    return send(bad_request());
                };
                effects.push(Effect::Browse {
                    conn,
                    req_id: id,
                    entity_id,
                    query,
                });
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
                session.remote.core_version = text("core");
                session.remote.os_version = text("os");
                info!(
                    conn,
                    model = text("model"),
                    api = session.remote.api_version,
                    core = session.remote.core_version,
                    os = session.remote.os_version,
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
        if msg == R2Event::AbortDriverSetup.as_ref() {
            return self.abort_setup_of(conn, effects);
        }
        let Some(session) = self.sessions.get_mut(&conn) else {
            return;
        };
        if !session.authenticated {
            return;
        }
        match R2Event::from_str(msg) {
            Ok(R2Event::EnterStandby) => {
                session.standby = true;
                self.end_holds_of(conn, effects);
            }
            Ok(R2Event::Disconnect) => {
                session.connected = false;
                self.end_holds_of(conn, effects);
            }
            Ok(R2Event::Connect) => {
                session.connected = true;
                // The Remote asks to connect again: each device it uses wakes up, also when it
                // used it already, so that a device that cannot be reached is tried again at
                // once. The first `connect` of a session follows the subscription that woke
                // the devices already.
                if session.connect_seen {
                    session.using.clear();
                }
                session.connect_seen = true;
                if session.standby {
                    warn!(conn, "connect in standby ends the standby");
                    self.end_standby(conn, effects);
                } else {
                    let message = outgoing::device_state(self.device_state);
                    effects.push(Effect::Send { conn, message });
                }
            }
            Ok(R2Event::ExitStandby) => self.end_standby(conn, effects),
            Ok(_) | Err(_) => debug!(conn, msg, "ignored event"),
        }
    }

    /// Handles a command for a remote entity with press-and-hold, if it is part of a hold:
    /// the start of a hold, a keep-alive, or `stop_send` while the entity holds a button.
    /// Returns `false` for any other command, which then ends the hold of the lane.
    fn press_and_hold(
        &mut self,
        conn: ConnId,
        req_id: u32,
        lane: &str,
        command: &wire::EntityCommand,
        params: &Map<String, Value>,
        effects: &mut Vec<Effect>,
    ) -> bool {
        let ok = |effects: &mut Vec<Effect>| {
            let message = outgoing::ok(req_id);
            effects.push(Effect::Send { conn, message });
        };
        let entity_id = &command.entity_id;
        let held = self
            .holds
            .get(lane)
            .filter(|hold| &hold.entity_id == entity_id);
        if command.cmd_id == IntgRemoteCommand::StopSend.as_ref() {
            let named = params.get("command").and_then(Value::as_str);
            // The Remote sends no command today: it releases what the entity holds.
            if held.is_none_or(|hold| named.is_some_and(|named| named != hold.command)) {
                return false;
            }
            self.end_hold(lane, ReleaseReason::Released, effects);
            ok(effects);
            return true;
        }
        let pressed = params.get("press") == Some(&Value::Bool(true));
        let name = params.get("command").and_then(Value::as_str);
        let (true, Some(name)) = (
            pressed && command.cmd_id == IntgRemoteCommand::SendCmd.as_ref(),
            name.filter(|name| !name.is_empty()),
        ) else {
            return false;
        };
        self.last_hold_id += 1;
        let generation = self.last_hold_id;
        let timer = Effect::StartHoldTimer {
            lane: lane.to_owned(),
            generation,
        };
        // The same button, still held: answered here, the handler has the hold.
        if let Some(hold) = self.holds.get_mut(lane)
            && &hold.entity_id == entity_id
            && hold.command == name
        {
            hold.generation = generation;
            hold.conn = conn;
            effects.push(timer);
            ok(effects);
            return true;
        }
        self.end_hold(lane, ReleaseReason::Replaced, effects);
        let hold = Hold {
            id: generation,
            entity_id: entity_id.clone(),
            conn,
            command: name.to_owned(),
            generation,
        };
        debug!(conn, entity = entity_id, command = name, "hold");
        effects.push(Effect::Dispatch(Dispatch {
            conn,
            req_id,
            entity_id: entity_id.clone(),
            cmd_id: command.cmd_id.clone(),
            params: params.clone(),
            hold: Some(HoldStart {
                id: hold.id,
                command: hold.command.clone(),
            }),
        }));
        effects.push(timer);
        self.holds.insert(lane.to_owned(), hold);
        true
    }

    /// Ends the hold of the lane, if it has one.
    fn end_hold(&mut self, lane: &str, reason: ReleaseReason, effects: &mut Vec<Effect>) {
        if let Some(hold) = self.holds.remove(lane) {
            debug!(
                entity = hold.entity_id,
                command = hold.command,
                ?reason,
                "hold ended"
            );
            effects.push(Effect::EndHold {
                hold: hold.id,
                reason,
            });
        }
    }

    /// Ends the holds of a Remote that is gone.
    fn end_holds_of(&mut self, conn: ConnId, effects: &mut Vec<Effect>) {
        let lanes = self.holds.iter().filter(|(_, hold)| hold.conn == conn);
        let lanes: Vec<String> = lanes.map(|(lane, _)| lane.clone()).collect();
        for lane in lanes {
            self.end_hold(&lane, ReleaseReason::RemoteGone, effects);
        }
    }

    /// Counts a malformed message of a Remote and closes the connection after too many in a
    /// row. A text message is answered; a binary frame has no id to answer.
    fn malformed(&mut self, conn: ConnId, error: Option<&ParseError>, effects: &mut Vec<Effect>) {
        let Some(session) = self.sessions.get_mut(&conn) else {
            return;
        };
        session.malformed += 1;
        if let Some(error) = error {
            debug!(conn, reason = error.reason, "malformed message");
            let message = outgoing::error(error.id.unwrap_or(0), 400, "BAD_REQUEST", error.reason);
            effects.push(Effect::Send { conn, message });
        } else {
            debug!(conn, "malformed binary message");
        }
        if session.malformed >= MAX_MALFORMED {
            info!(conn, "closing: too many malformed messages");
            effects.push(Effect::Close {
                conn,
                code: CLOSE_POLICY,
            });
        }
    }

    /// Ends the standby of a Remote and sends what it missed: the device state, then entities,
    /// then their states.
    fn end_standby(&mut self, conn: ConnId, effects: &mut Vec<Effect>) {
        let Some(session) = self.sessions.get_mut(&conn) else {
            return;
        };
        session.standby = false;
        let mut send = |message| effects.push(Effect::Send { conn, message });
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
                let mut attributes = effective(&self.devices, record);
                // As a change of the connection sends it: an entity without a state yet is
                // unknown, also after it was unavailable.
                attributes.entry(STATE).or_insert(UNKNOWN.into());
                send(outgoing::entity_change(&EntityState {
                    entity_type: &record.def.entity_type,
                    entity_id: &id,
                    attributes: &attributes,
                }));
            }
        }
    }

    #[cfg(test)]
    fn remote(&self, conn: ConnId) -> Option<&RemoteInfo> {
        self.sessions.get(&conn).map(|session| &session.remote)
    }
}

/// Whether a version such as `0.88.2-bt` is the release `minimum` or a later one. A suffix
/// after `-` or `+` is ignored, a missing minor or patch number counts as 0, and a version
/// that is missing or not a release is older.
fn release_at_least(version: Option<&str>, minimum: [u32; 3]) -> bool {
    let Some(version) = version else {
        return false;
    };
    let release = version.split(['-', '+']).next().unwrap_or_default();
    let mut numbers = [0; 3];
    for (index, part) in release.split('.').enumerate() {
        match (numbers.get_mut(index), part.parse()) {
            (Some(number), Ok(value)) => *number = value,
            _ => return false,
        }
    }
    numbers >= minimum
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// The instance of every device and entity of the tests.
    const T: Instance = Instance(0);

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
                Effect::Use {
                    device,
                    wanted,
                    woken,
                } => {
                    let mut s = json!({ "device": device });
                    if let Some(wanted) = wanted {
                        s["wanted"] = json!(wanted);
                    }
                    if *woken {
                        s["woken"] = json!(true);
                    }
                    s
                }
                Effect::StartSetup { setup, request } => json!({
                    "start_setup": setup,
                    "reconfigure": request.reconfigure,
                    "language": request.language,
                    "values": request.values.iter().collect::<std::collections::BTreeMap<_, _>>(),
                }),
                Effect::SetupReply { setup, data, .. } => match data {
                    UserData::Input(values) => json!({
                        "setup_reply": setup,
                        "values": values.iter().collect::<std::collections::BTreeMap<_, _>>(),
                    }),
                    UserData::Confirm(confirm) => {
                        json!({ "setup_reply": setup, "confirm": confirm })
                    }
                },
                Effect::AbortSetup { setup } => json!({ "abort_setup": setup }),
                #[cfg(feature = "artwork")]
                Effect::Artwork { used, unused } => json!({ "used": used, "unused": unused }),
                Effect::StartVoice { session, info } => json!({
                    "start_voice": session,
                    "entity": info.entity_id,
                    "session_id": info.session_id,
                    "sample_rate": info.audio.sample_rate,
                    "profile": info.profile_id,
                    "speech": info.speech_response,
                    "timeout": info.timeout.as_secs(),
                }),
                Effect::VoiceAudio { session, chunk } => json!({
                    "voice_audio": session,
                    "chunk": chunk.as_ref().map(|chunk| chunk.to_vec()),
                }),
                Effect::AbortVoice { session } => json!({ "abort_voice": session }),
                Effect::Browse {
                    conn,
                    req_id,
                    entity_id,
                    query,
                } => json!({
                    "browse": entity_id,
                    "from": conn,
                    "req_id": req_id,
                    "search": matches!(query, MediaQuery::Search(_)),
                }),
                Effect::Dispatch(dispatch) => {
                    let mut s = json!({
                        "dispatch": dispatch.entity_id,
                        "cmd_id": dispatch.cmd_id,
                        "params": dispatch.params,
                        "from": dispatch.conn,
                        "req_id": dispatch.req_id,
                    });
                    if let Some(hold) = &dispatch.hold {
                        s["hold"] = json!({ "id": hold.id, "command": hold.command });
                    }
                    s
                }
                Effect::StartHoldTimer { lane, generation } => {
                    json!({ "hold_timer": lane, "generation": generation })
                }
                Effect::EndHold { hold, reason } => {
                    json!({ "end_hold": hold, "reason": format!("{reason:?}") })
                }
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
        assert_eq!(data(&effects[0])["name"], "Example");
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
        // A driver that runs is connected until it says otherwise.
        assert_eq!(data(&effects[0])["state"], "CONNECTED");

        core.handle(Input::SetDeviceState(DeviceState::Error));
        let effects = core.handle(event(1, "connect"));
        assert_eq!(
            summary(&effects),
            [json!({ "to": 1, "msg": "device_state" })]
        );
        assert_eq!(data(&effects[0])["state"], "ERROR");
    }

    #[test]
    fn unsupported_requests_get_501() {
        let mut core = core_with(&[1]);
        // Unknown, and known but not supported yet.
        for msg in ["make_coffee", "get_runtime_info"] {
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
    fn a_voice_frame_resets_the_count_of_malformed_messages() {
        let mut core = core_with(&[1]);
        for _ in 0..9 {
            core.handle(malformed(1, None));
        }
        // A frame of a session the driver does not know is still a well-formed message.
        frame(&mut core, 1, VoiceFrame::End { session_id: 3 });
        for _ in 0..9 {
            let effects = core.handle(malformed(1, None));
            assert!(!effects.iter().any(|e| matches!(e, Effect::Close { .. })));
        }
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

        let effects = core.handle(Input::SetDeviceState(DeviceState::Error));
        assert_eq!(
            summary(&effects),
            [json!({ "to": 2, "msg": "device_state" })]
        );

        let effects = core.handle(event(1, "exit_standby"));
        assert_eq!(
            summary(&effects),
            [json!({ "to": 1, "msg": "device_state" })]
        );
        assert_eq!(data(&effects[0])["state"], "ERROR");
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
                core_version: Some("2.9.0".into()),
                os_version: None,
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

        let effects = core.handle(Input::SetDeviceState(DeviceState::Error));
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
        core.add_entity(entity.def, entity.attributes, T, None, false)
            .unwrap()
    }

    fn update(core: &mut Core, id: &str, attributes: Value) -> Vec<Effect> {
        core.handle(Input::UpdateEntity {
            id: id.to_owned(),
            instance: T,
            attributes: attributes.as_object().unwrap().clone(),
        })
    }

    fn remove(core: &mut Core, id: &str) -> Vec<Effect> {
        core.handle(Input::RemoveEntity {
            id: id.to_owned(),
            instance: T,
        })
    }

    /// Subscribes and returns what was sent besides the response: the states of the entities
    /// subscribed to now.
    fn subscribe(core: &mut Core, conn: ConnId, ids: &[&str]) -> Vec<Effect> {
        let mut effects = core.handle(request(
            conn,
            50,
            "subscribe_events",
            Some(json!({ "entity_ids": ids })),
        ));
        assert_eq!(
            summary(&effects[..1]),
            [json!({ "to": conn, "msg": "result", "req_id": 50, "code": 200 })]
        );
        effects.remove(0);
        effects
    }

    /// The effects without the `entity_change` events.
    fn without_changes(effects: &[Effect]) -> Vec<Value> {
        let summary = summary(effects).into_iter();
        summary.filter(|s| s["msg"] != "entity_change").collect()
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
            .add_entity(duplicate.def, duplicate.attributes, T, None, false)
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
        let effects = core.redefine_entity(redefined.def, T).unwrap();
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
            .redefine_entity(Switch::entity("s", "S").def, T)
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

        core.redefine_entity(Switch::entity("s", "New").def, T)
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

        // The request ends the standby; the response delivers the change.
        let effects = core.handle(request(1, 4, "get_entity_states", None));
        assert_eq!(
            summary(&effects),
            [
                json!({ "to": 1, "msg": "device_state" }),
                json!({ "to": 1, "msg": "entity_states", "req_id": 4, "code": 200 })
            ]
        );
        assert_eq!(data(&effects[1])[0]["attributes"], json!({ "state": "ON" }));
        let effects = core.handle(event(1, "exit_standby"));
        assert_eq!(
            summary(&effects),
            [json!({ "to": 1, "msg": "device_state" })]
        );
    }

    #[test]
    fn a_request_or_connect_ends_the_standby() {
        for wake in [
            request(1, 4, "get_driver_version", None),
            event(1, "connect"),
        ] {
            let mut core = core_with(&[1]);
            add(&mut core, Switch::entity("a", "A"));
            subscribe(&mut core, 1, &["a"]);
            core.handle(event(1, "enter_standby"));
            update(&mut core, "a", json!({ "state": "ON" }));

            let effects = core.handle(wake);
            let summary = summary(&effects);
            assert_eq!(summary[0], json!({ "to": 1, "msg": "device_state" }));
            assert_eq!(summary[1], json!({ "to": 1, "msg": "entity_change" }));
            // Later changes are events again.
            let effects = update(&mut core, "a", json!({ "state": "OFF" }));
            assert_eq!(changes(&effects).len(), 1);
        }
    }

    #[test]
    fn subscribing_sends_the_state_of_entities_that_exist() {
        let mut core = core_with(&[1]);
        add(
            &mut core,
            Switch::entity("a", "A").with_attributes(SwitchState::On),
        );
        add(&mut core, Switch::entity("empty", "Empty"));
        // The Remote read the states before it subscribed.
        core.handle(request(1, 4, "get_entity_states", None));

        let effects = subscribe(&mut core, 1, &["a", "empty", "later", "a"]);
        // An entity without a state yet is unknown.
        assert_eq!(
            changes(&effects),
            [
                json!({ "to": 1, "id": "a", "attributes": { "state": "ON" } }),
                json!({ "to": 1, "id": "empty", "attributes": { "state": "UNKNOWN" } })
            ]
        );
        // Subscribed already: nothing new.
        assert!(subscribe(&mut core, 1, &["a"]).is_empty());
        assert!(subscribe(&mut core, 1, &[]).is_empty());
        // All entities: those that were not subscribed.
        add(
            &mut core,
            Switch::entity("b", "B").with_attributes(SwitchState::Off),
        );
        core.handle(request(
            1,
            5,
            "unsubscribe_events",
            Some(json!({ "entity_ids": ["a", "b"] })),
        ));
        let effects = subscribe(&mut core, 1, &[]);
        assert_eq!(changes(&effects).len(), 2);
    }

    #[test]
    fn an_entity_without_a_state_is_unknown_when_its_device_is_back_during_standby() {
        use DeviceConnection::{Connected, Unreachable};
        let mut core = core_with(&[1]);
        core.add_device("x".into(), T).unwrap();
        add_to(&mut core, "x", Switch::entity("x1", "X1"));
        core.handle(request(1, 4, "get_entity_states", None));
        subscribe(&mut core, 1, &["x1"]);

        let effects = connection(&mut core, "x", Unreachable);
        assert_eq!(
            changes(&effects),
            [json!({ "to": 1, "id": "x1", "attributes": { "state": "UNAVAILABLE" } })]
        );
        core.handle(event(1, "enter_standby"));
        assert!(changes(&connection(&mut core, "x", Connected)).is_empty());
        let effects = core.handle(event(1, "exit_standby"));
        let missed: Vec<_> = effects
            .iter()
            .filter(|e| matches!(e, Effect::Send { message, .. } if message.msg.as_deref() == Some("entity_change")))
            .map(data)
            .collect();
        assert_eq!(missed.len(), 1, "{:?}", summary(&effects));
        assert_eq!(missed[0]["attributes"], json!({ "state": "UNKNOWN" }));
    }

    #[test]
    fn subscribing_before_reading_the_states_sends_no_states() {
        let mut core = core_with(&[1]);
        add(
            &mut core,
            Switch::entity("a", "A").with_attributes(SwitchState::On),
        );

        // The start of a session: the response brings the states.
        assert!(subscribe(&mut core, 1, &[]).is_empty());
        let effects = core.handle(request(1, 4, "get_entity_states", None));
        assert_eq!(data(&effects[0]).as_array().unwrap().len(), 1);
        // A later change is an event.
        assert_eq!(
            changes(&update(&mut core, "a", json!({ "state": "OFF" }))).len(),
            1
        );
    }

    #[test]
    fn states_and_changes_leave_out_types_the_remote_does_not_know() {
        let mut core = core_with(&[1]);
        core.handle(response(1, 2, "supported_entity_types", json!(["switch"])));
        let unknown = Raw::entity("ir_emitter", "ir", "IR")
            .with_attributes(RawUpdate::new().set("state", "ON"));
        add(&mut core, unknown);
        add(
            &mut core,
            Switch::entity("a", "A").with_attributes(SwitchState::On),
        );

        core.handle(request(1, 3, "get_entity_states", None));
        let effects = subscribe(&mut core, 1, &[]);
        assert_eq!(changes(&effects).len(), 1);
        let effects = core.handle(request(1, 4, "get_entity_states", None));
        let states = data(&effects[0]);
        assert_eq!(states.as_array().unwrap().len(), 1);
        assert_eq!(states[0]["entity_id"], "a");
        assert!(update(&mut core, "ir", json!({ "state": "OFF" })).is_empty());
    }

    #[test]
    fn the_unit_of_a_sensor_is_sent_with_its_value() {
        let mut core = core_with(&[1]);
        let sensor = Raw::entity("sensor", "t", "T")
            .with_attributes(RawUpdate::new().set("value", 20).set("unit", "°C"));
        add(&mut core, sensor);
        subscribe(&mut core, 1, &["t"]);

        let effects = update(&mut core, "t", json!({ "unit": "°F" }));
        assert_eq!(
            changes(&effects),
            [json!({ "to": 1, "id": "t", "attributes": { "unit": "°F", "value": 20 } })]
        );
        // Other entity types send the unit alone.
        let other =
            Raw::entity("climate", "c", "C").with_attributes(RawUpdate::new().set("value", 1));
        add(&mut core, other);
        subscribe(&mut core, 1, &["c"]);
        let effects = update(&mut core, "c", json!({ "unit": "x" }));
        assert_eq!(
            changes(&effects),
            [json!({ "to": 1, "id": "c", "attributes": { "unit": "x" } })]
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

    /// A core with Remote 1 and 2, and the device `tv` with the remote `r`, which has
    /// press-and-hold, and the switch `s`; the remote `plain` has no press-and-hold.
    fn core_with_remote() -> Core {
        use crate::entity::Remote;
        let mut core = core_with(&[1, 2]);
        core.add_device("tv".into(), T).unwrap();
        add_to(
            &mut core,
            "tv",
            Remote::entity("r", "R").with_press_and_hold(),
        );
        add_to(&mut core, "tv", Switch::entity("s", "S"));
        add(&mut core, Remote::entity("plain", "Plain"));
        core
    }

    fn press(core: &mut Core, conn: ConnId, req_id: u32, entity: &str, key: &str) -> Vec<Value> {
        let params = json!({ "command": key, "repeat": 4, "press": true });
        let command = json!({ "entity_id": entity, "cmd_id": "send_cmd", "params": params });
        summary(&core.handle(request(conn, req_id, "entity_command", Some(command))))
    }

    fn command(
        core: &mut Core,
        req_id: u32,
        entity: &str,
        cmd_id: &str,
        params: Value,
    ) -> Vec<Value> {
        let command = json!({ "entity_id": entity, "cmd_id": cmd_id, "params": params });
        summary(&core.handle(request(1, req_id, "entity_command", Some(command))))
    }

    fn answered(conn: ConnId, req_id: u32) -> Value {
        json!({ "to": conn, "msg": "result", "req_id": req_id, "code": 200 })
    }

    fn end_hold(hold: u64, reason: &str) -> Value {
        json!({ "end_hold": hold, "reason": reason })
    }

    fn timer(generation: u64) -> Value {
        json!({ "hold_timer": "device:tv", "generation": generation })
    }

    #[test]
    fn a_held_button_is_one_hold_and_one_release() {
        let mut core = core_with_remote();
        let params = json!({ "command": "VOLUME_UP", "repeat": 4, "press": true });
        // The first request of the held button starts the hold.
        assert_eq!(
            press(&mut core, 1, 10, "r", "VOLUME_UP"),
            [
                json!({
                    "dispatch": "r", "cmd_id": "send_cmd", "params": params, "from": 1,
                    "req_id": 10, "hold": { "id": 1, "command": "VOLUME_UP" }
                }),
                timer(1),
            ]
        );
        // The others are answered by the library, and restart the keep-alive limit.
        assert_eq!(
            press(&mut core, 1, 11, "r", "VOLUME_UP"),
            [timer(2), answered(1, 11)]
        );
        assert!(
            core.handle(Input::HoldTimeout {
                lane: "device:tv".into(),
                generation: 1
            })
            .is_empty()
        );
        // The release, as the Remote sends it today: without the command.
        assert_eq!(
            command(&mut core, 12, "r", "stop_send", json!({})),
            [end_hold(1, "Released"), answered(1, 12)]
        );
        // With nothing held, `stop_send` goes to the handler as a stop.
        assert_eq!(
            command(&mut core, 13, "r", "stop_send", json!({})),
            [
                json!({ "dispatch": "r", "cmd_id": "stop_send", "params": {}, "from": 1, "req_id": 13 })
            ]
        );
    }

    #[test]
    fn a_hold_ends_by_the_keep_alive_limit_and_when_the_remote_is_gone() {
        let mut core = core_with_remote();
        press(&mut core, 1, 10, "r", "VOLUME_UP");
        let timeout = Input::HoldTimeout {
            lane: "device:tv".into(),
            generation: 1,
        };
        assert_eq!(
            summary(&core.handle(timeout)),
            [end_hold(1, "KeepAliveTimeout")]
        );

        press(&mut core, 1, 11, "r", "VOLUME_UP");
        assert_eq!(
            summary(&core.handle(event(1, "enter_standby"))),
            [end_hold(2, "RemoteGone")]
        );

        press(&mut core, 2, 12, "r", "VOLUME_UP");
        // Another Remote's disconnect does not end it.
        assert!(summary(&core.handle(Input::Disconnected { conn: 1 })).is_empty());
        assert_eq!(
            summary(&core.handle(Input::Disconnected { conn: 2 })),
            [end_hold(3, "RemoteGone")]
        );
    }

    #[test]
    fn another_command_of_the_device_ends_a_hold_first() {
        let mut core = core_with_remote();
        press(&mut core, 1, 10, "r", "VOLUME_UP");
        let effects = command(&mut core, 11, "s", "on", json!({}));
        assert_eq!(effects[0], end_hold(1, "Replaced"));
        assert_eq!(effects[1]["dispatch"], "s");

        // Another held button of the same entity.
        press(&mut core, 1, 12, "r", "VOLUME_UP");
        let effects = press(&mut core, 1, 13, "r", "VOLUME_DOWN");
        assert_eq!(effects[0], end_hold(2, "Replaced"));
        assert_eq!(
            effects[1]["hold"],
            json!({ "id": 3, "command": "VOLUME_DOWN" })
        );

        // A `stop_send` of another command does not release it, and stops as a command.
        let effects = command(
            &mut core,
            14,
            "r",
            "stop_send",
            json!({ "command": "MUTE" }),
        );
        assert_eq!(effects[0], end_hold(3, "Replaced"));
        assert_eq!(effects[1]["cmd_id"], "stop_send");
    }

    #[test]
    fn a_hold_ends_when_its_entity_is_removed() {
        let mut core = core_with_remote();
        press(&mut core, 1, 10, "r", "VOLUME_UP");
        let effects = core.handle(Input::RemoveEntity {
            id: "r".into(),
            instance: T,
        });
        assert_eq!(summary(&effects)[0], end_hold(1, "Removed"));
    }

    #[test]
    fn a_remote_without_press_and_hold_gets_the_requests_as_they_are() {
        let mut core = core_with_remote();
        for req_id in [10, 11] {
            let effects = press(&mut core, 1, req_id, "plain", "VOLUME_UP");
            assert_eq!(effects.len(), 1);
            assert_eq!(effects[0]["req_id"], req_id);
            assert!(effects[0].get("hold").is_none());
        }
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

    // ---- media position ------------------------------------------------------------------

    #[test]
    fn a_kept_position_is_sent_as_the_driver_reported_it() {
        use crate::entity::MediaPlayer;

        let mut core = core_with(&[1]);
        add(&mut core, MediaPlayer::entity("player", "Player"));
        subscribe(&mut core, 1, &["player"]);
        let playing = json!({
            "state": "PLAYING", "media_position": 100, "media_duration": 300,
            "media_position_updated_at": "2026-12-12T10:00:00.000Z"
        });
        update(&mut core, "player", playing.clone());
        // Later, in the entity states and after standby: unchanged.
        core.set_now(SystemTime::now() + Duration::from_secs(600));
        let effects = core.handle(request(1, 60, "get_entity_states", None));
        assert_eq!(data(&effects[0])[0]["attributes"], playing);
        core.handle(event(1, "enter_standby"));
        update(&mut core, "player", json!({ "volume": 20 }));
        let effects = core.handle(event(1, "exit_standby"));
        let mut expected = playing;
        expected["volume"] = json!(20);
        // After the device state.
        assert_eq!(data(&effects[1])["attributes"], expected);
    }

    #[test]
    fn the_position_and_its_time_are_sent_together() {
        use crate::entity::MediaPlayer;

        let mut core = core_with(&[1]);
        // 2026-12-12T10:00:00.250Z.
        core.set_now(std::time::UNIX_EPOCH + Duration::from_millis(1_797_069_600_250));
        add(&mut core, MediaPlayer::entity("player", "Player"));
        subscribe(&mut core, 1, &["player"]);
        let first = json!({ "media_position": 0, "media_position_updated_at": "10:00" });
        let effects = update(&mut core, "player", first.clone());
        assert_eq!(data(&effects[0])["attributes"], first);

        // The same position at a later time.
        let again = json!({ "media_position": 0, "media_position_updated_at": "10:05" });
        let effects = update(&mut core, "player", again.clone());
        assert_eq!(data(&effects[0])["attributes"], again);
        // Another position without a time: the time of now.
        let effects = update(&mut core, "player", json!({ "media_position": 7 }));
        assert_eq!(
            data(&effects[0])["attributes"],
            json!({ "media_position": 7, "media_position_updated_at": "2026-12-12T10:00:00.250Z" })
        );
        // The same position again, without a time, with another change: no new time.
        let effects = update(
            &mut core,
            "player",
            json!({ "media_position": 7, "volume": 3 }),
        );
        assert_eq!(data(&effects[0])["attributes"], json!({ "volume": 3 }));
    }

    #[test]
    fn a_cleared_position_is_sent_without_a_time() {
        use crate::entity::{MediaPlayer, MediaPlayerUpdate};

        let mut core = core_with(&[1]);
        add(&mut core, MediaPlayer::entity("player", "Player"));
        subscribe(&mut core, 1, &["player"]);
        update(
            &mut core,
            "player",
            json!({ "media_position": 7, "media_title": "x" }),
        );
        let cleared = MediaPlayer::attributes(MediaPlayerUpdate::new().clear_position());
        let effects = update(&mut core, "player", Value::Object(cleared));
        assert_eq!(
            data(&effects[0])["attributes"],
            json!({ "media_position": null, "media_position_updated_at": null })
        );
        // Cleared is kept: clearing again sends nothing.
        let cleared = MediaPlayer::attributes(MediaPlayerUpdate::new().clear_position());
        assert!(update(&mut core, "player", Value::Object(cleared)).is_empty());
        let effects = core.handle(request(1, 60, "get_entity_states", None));
        assert_eq!(
            data(&effects[0])[0]["attributes"]["media_position"],
            Value::Null
        );
    }

    // ---- devices -------------------------------------------------------------------------

    use DeviceConnection::{Connected, Connecting, Disconnected, Unreachable};

    /// A core with the Remotes 1 and 2, the device `bridge` with the switches `a` (on) and `b`
    /// (no state), and the switch `solo` (on) without a device. Remote 1 subscribed to all.
    fn core_with_device() -> Core {
        let mut core = core_with(&[1, 2]);
        core.add_device("bridge".into(), T).unwrap();
        let on = Switch::entity("a", "A").with_attributes(SwitchState::On);
        add_to(&mut core, "bridge", on);
        add_to(&mut core, "bridge", Switch::entity("b", "B"));
        add(
            &mut core,
            Switch::entity("solo", "Solo").with_attributes(SwitchState::On),
        );
        let effects = core.handle(request(1, 50, "subscribe_events", None));
        assert_eq!(
            without_changes(&effects),
            [
                json!({ "to": 1, "msg": "result", "req_id": 50, "code": 200 }),
                json!({ "device": "bridge", "wanted": true, "woken": true })
            ]
        );
        core
    }

    fn add_to<K: EntityKind>(core: &mut Core, device: &str, entity: Entity<K>) -> Vec<Effect> {
        let device = Some(device.to_owned());
        core.add_entity(
            entity.def,
            entity.attributes,
            T,
            device.map(|d| (d, T)),
            false,
        )
        .unwrap()
    }

    fn connection(core: &mut Core, device: &str, connection: DeviceConnection) -> Vec<Effect> {
        let device = device.to_owned();
        core.handle(Input::SetConnection {
            device,
            instance: T,
            connection,
        })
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
        core.add_device("bridge".into(), T).unwrap();
        let error = core.add_device("bridge".into(), T).unwrap_err();
        assert!(matches!(error, Error::DuplicateDevice(id) if id == "bridge"));

        let entity = Switch::entity("a", "A");
        let error = core
            .add_entity(
                entity.def,
                entity.attributes,
                T,
                Some(("nothing".into(), T)),
                false,
            )
            .unwrap_err();
        assert!(matches!(error, Error::UnknownDevice(id) if id == "nothing"));
        assert!(core.entities.is_empty());
    }

    #[test]
    fn removing_a_device_removes_its_entities() {
        let mut core = core_with_device();
        report_types(&mut core, 1, &ALL_TYPES);

        let (entities, effects) = core.remove_device("bridge", T);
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
        assert!(core.remove_device("bridge", T).1.is_empty());
        assert!(connection(&mut core, "bridge", Unreachable).is_empty());
        let entity = Switch::entity("c", "C");
        assert!(
            core.add_entity(
                entity.def,
                entity.attributes,
                T,
                Some(("bridge".into(), T)),
                false
            )
            .is_err()
        );
    }

    #[test]
    fn entities_of_a_device_that_cannot_be_used_are_unavailable() {
        let mut core = core_with_device();
        let effects = connection(&mut core, "bridge", Unreachable);
        let effects: Vec<_> = state_events(&effects).into_iter().take(2).collect();
        assert_eq!(
            effects,
            [
                json!({ "to": 1, "a": { "state": "UNAVAILABLE" } }),
                json!({ "to": 1, "b": { "state": "UNAVAILABLE" } })
            ]
        );
        let unavailable = json!({ "a": "UNAVAILABLE", "b": "UNAVAILABLE", "solo": "ON" });
        assert_eq!(states(&mut core), unavailable);

        // Connecting again after that: still unavailable, nothing is sent.
        assert!(connection(&mut core, "bridge", Connecting).is_empty());
        assert_eq!(states(&mut core), unavailable);
    }

    #[test]
    fn connecting_keeps_the_states_of_the_entities() {
        let mut core = core_with_device();
        // A device that connects at once sends nothing: no unavailable state for a moment.
        assert!(connection(&mut core, "bridge", Connecting).is_empty());
        assert_eq!(states(&mut core)["a"], "ON");
        assert!(connection(&mut core, "bridge", Connected).is_empty());

        // Also after it was connected, and a failed attempt then makes them unavailable.
        assert!(connection(&mut core, "bridge", Connecting).is_empty());
        let effects = connection(&mut core, "bridge", Unreachable);
        assert_eq!(
            state_events(&effects)[0],
            json!({ "to": 1, "a": { "state": "UNAVAILABLE" } })
        );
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
                json!({ "to": 1, "b": { "state": "UNKNOWN" } })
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
        // Neither the entities nor the device state of the driver change.
        assert!(connection(&mut core, "bridge", Connected).is_empty());
        assert!(connection(&mut core, "bridge", Disconnected).is_empty());
        // The same connection again changes nothing.
        assert!(connection(&mut core, "bridge", Disconnected).is_empty());
        assert_eq!(states(&mut core)["a"], "ON");

        // From unavailable to disconnected the entities show their state again.
        connection(&mut core, "bridge", Unreachable);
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
    fn a_device_connection_does_not_change_the_device_state() {
        let mut core = core_with(&[1]);
        core.add_device("x".into(), T).unwrap();
        core.add_device("y".into(), T).unwrap();
        let device_state = |core: &mut Core| {
            let effects = core.handle(request(1, 7, "get_device_state", None));
            data(&effects[0])["state"].clone()
        };

        // Whatever the devices do, the driver is connected and says nothing.
        for (device, connection) in [
            ("x", Unreachable),
            ("y", Connecting),
            ("y", Connected),
            ("x", Disconnected),
            ("y", Disconnected),
        ] {
            assert!(connection_of(&mut core, device, connection).is_empty());
            assert_eq!(device_state(&mut core), "CONNECTED");
        }

        // A state the driver sets itself holds, whatever the devices do then.
        let effects = core.handle(Input::SetDeviceState(DeviceState::Error));
        assert_eq!(
            state_events(&effects),
            [json!({ "to": 1, "device_state": "ERROR" })]
        );
        assert!(connection_of(&mut core, "x", Connected).is_empty());
        let (_, effects) = core.remove_device("x", T);
        assert!(effects.is_empty());
        assert_eq!(device_state(&mut core), "ERROR");
    }

    fn connection_of(core: &mut Core, device: &str, connection: DeviceConnection) -> Vec<Effect> {
        self::connection(core, device, connection)
    }

    /// The `Wanted` effects among the effects.
    fn wanted(effects: &[Effect]) -> Vec<Value> {
        let wanted = effects.iter().filter_map(|e| match e {
            Effect::Use {
                device,
                wanted: Some(wanted),
                ..
            } => Some(json!({ "device": device, "wanted": wanted })),
            _ => None,
        });
        wanted.collect()
    }

    #[test]
    fn a_device_is_wanted_while_an_awake_remote_uses_one_of_its_entities() {
        let mut core = core_with(&[1, 2]);
        core.add_device("x".into(), T).unwrap();
        core.add_device("y".into(), T).unwrap();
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
    fn a_device_is_woken_each_time_a_remote_starts_to_use_it() {
        let mut core = core_with(&[1, 2]);
        core.add_device("x".into(), T).unwrap();
        core.add_device("y".into(), T).unwrap();
        add_to(&mut core, "x", Switch::entity("x1", "X1"));
        add_to(&mut core, "x", Switch::entity("x2", "X2"));
        add_to(&mut core, "y", Switch::entity("y1", "Y1"));
        let ids = |ids: &[&str]| Some(json!({ "entity_ids": ids }));
        let woken = |effects: Vec<Effect>| {
            let woken = effects.into_iter().filter_map(|e| match e {
                Effect::Use {
                    device,
                    woken: true,
                    ..
                } => Some(device),
                _ => None,
            });
            woken.collect::<Vec<_>>()
        };

        assert_eq!(
            woken(core.handle(request(1, 1, "subscribe_events", ids(&["x1"])))),
            ["x"]
        );
        // A further entity of the device is no wake, a second Remote is one.
        assert!(woken(core.handle(request(1, 2, "subscribe_events", ids(&["x2"])))).is_empty());
        assert_eq!(
            woken(core.handle(request(2, 1, "subscribe_events", ids(&["x1"])))),
            ["x"]
        );

        // Standby and back, while the other Remote keeps the device wanted.
        assert!(woken(core.handle(event(1, "enter_standby"))).is_empty());
        assert_eq!(woken(core.handle(event(1, "exit_standby"))), ["x"]);
        assert!(woken(core.handle(event(1, "exit_standby"))).is_empty());
        assert!(woken(core.handle(event(1, "disconnect"))).is_empty());
        assert_eq!(woken(core.handle(event(1, "connect"))), ["x"]);
        // A connect while the Remote uses the device already is a wake too, in one step
        // with nothing else.
        let effects = core.handle(event(1, "connect"));
        let used: Vec<_> = effects
            .iter()
            .filter(|e| matches!(e, Effect::Use { .. }))
            .collect();
        assert_eq!(
            summary(&effects[effects.len() - used.len()..]),
            [json!({ "device": "x", "woken": true })]
        );
        // The first use of a device is a wake and a change of the value in one step.
        core.add_device("z".into(), T).unwrap();
        add_to(&mut core, "z", Switch::entity("z1", "Z1"));
        let effects = core.handle(request(1, 3, "subscribe_events", ids(&["z1"])));
        assert_eq!(
            summary(&effects[1..]),
            [json!({ "device": "z", "wanted": true, "woken": true })]
        );

        // A device that is removed and added again starts over.
        core.remove_device("x", T);
        core.add_device("x".into(), T).unwrap();
        assert_eq!(
            woken(add_to(&mut core, "x", Switch::entity("x1", "X1"))),
            ["x"]
        );
    }

    #[test]
    fn a_session_start_wakes_a_device_once() {
        let mut core = core_with(&[1]);
        core.add_device("x".into(), T).unwrap();
        add_to(&mut core, "x", Switch::entity("x1", "X1"));
        let woken = |effects: &[Effect]| {
            effects
                .iter()
                .filter(|e| matches!(e, Effect::Use { woken: true, .. }))
                .count()
        };

        // The order of a Remote at the start of a session: subscribe, then connect.
        let ids = Some(json!({ "entity_ids": ["x1"] }));
        assert_eq!(
            woken(&core.handle(request(1, 1, "subscribe_events", ids))),
            1
        );
        assert_eq!(woken(&core.handle(event(1, "connect"))), 0);
        // A later connect asks to connect again: a wake.
        assert_eq!(woken(&core.handle(event(1, "connect"))), 1);
    }

    #[test]
    fn a_remote_that_did_not_authenticate_wants_nothing() {
        let mut core = core(Some(TOKEN));
        core.add_device("x".into(), T).unwrap();
        add_to(&mut core, "x", Switch::entity("x1", "X1"));
        core.handle(Input::Connected {
            conn: 1,
            header_auth: false,
        });
        let effects = core.handle(request(1, 1, "subscribe_events", None));
        assert!(wanted(&effects).is_empty());
    }

    #[test]
    fn a_removed_device_or_entity_is_not_changed_through_its_old_instance() {
        let mut core = core_with(&[1]);
        let (old, new) = (Instance(1), Instance(2));
        core.add_device("x".into(), old).unwrap();
        core.remove_device("x", old);
        core.add_device("x".into(), new).unwrap();
        // An add, a connection and a remove of the old device do nothing to the new one.
        let entity = Switch::entity("x1", "X1");
        let error = core
            .add_entity(
                entity.def,
                entity.attributes,
                T,
                Some(("x".into(), old)),
                false,
            )
            .unwrap_err();
        assert!(matches!(error, Error::UnknownDevice(_)));
        let entity = Switch::entity("x1", "X1").with_attributes(SwitchState::On);
        core.add_entity(
            entity.def,
            entity.attributes,
            old,
            Some(("x".into(), new)),
            false,
        )
        .unwrap();
        let connection = core.handle(Input::SetConnection {
            device: "x".into(),
            instance: old,
            connection: Unreachable,
        });
        assert!(connection.is_empty());
        let (entities, effects) = core.remove_device("x", old);
        assert!(entities.is_empty() && effects.is_empty());
        assert!(core.has_device("x", new));

        // The entity `x1` is the instance `old`: another instance changes nothing.
        subscribe(&mut core, 1, &["x1"]);
        let attributes = json!({ "state": "OFF" }).as_object().unwrap().clone();
        let update = Input::UpdateEntity {
            id: "x1".into(),
            instance: new,
            attributes,
        };
        assert!(core.handle(update).is_empty());
        let redefined = core.redefine_entity(Switch::entity("x1", "New").def, new);
        assert!(matches!(redefined, Err(Error::UnknownEntity(_))));
        let removed = core.handle(Input::RemoveEntity {
            id: "x1".into(),
            instance: new,
        });
        assert!(removed.is_empty());
        assert!(core.has_entity("x1", old));
    }

    // ---- setup ---------------------------------------------------------------------------

    use crate::setup::{Confirmation, Field, Form};

    /// A core with a setup flow and the Remotes 1 and 2. Remote 1 reported the API version.
    fn core_with_flow(api: Option<&str>) -> Core {
        let metadata = DriverMetadata::new("example", "Example", "1.2.3").unwrap();
        let mut core = Core::new(Arc::new(metadata), None).with_setup_flow();
        for conn in [1, 2] {
            core.handle(Input::Connected {
                conn,
                header_auth: false,
            });
        }
        if let Some(api) = api {
            core.handle(response(1, 1, "version", json!({ "api": api })));
        }
        core
    }

    /// Starts a setup from Remote 1 and returns its id.
    fn start_setup(core: &mut Core) -> u64 {
        let effects = core.handle(request(
            1,
            10,
            "setup_driver",
            Some(json!({ "setup_data": {} })),
        ));
        match effects.last() {
            Some(Effect::StartSetup { setup, .. }) => *setup,
            other => panic!("the setup does not start: {other:?}"),
        }
    }

    fn form() -> Page {
        Page::Input(Form::new("Pairing").field(Field::password("pin", "PIN")))
    }

    fn show(core: &mut Core, setup: u64, page: Page, invalid: Option<&str>) -> Vec<Effect> {
        core.handle(Input::SetupPage {
            setup,
            number: 1,
            page,
            invalid: invalid.map(Text::en),
        })
    }

    fn finish(core: &mut Core, setup: u64, result: Result<(), SetupError>) -> Vec<Effect> {
        core.handle(Input::SetupFinished { setup, result })
    }

    fn user_data(core: &mut Core, conn: ConnId, data: Value) -> Vec<Effect> {
        core.handle(request(conn, 20, "set_driver_user_data", Some(data)))
    }

    fn ok(conn: ConnId, req_id: u32) -> Value {
        json!({ "to": conn, "msg": "result", "req_id": req_id, "code": 200 })
    }

    fn setup_event(conn: ConnId) -> Value {
        json!({ "to": conn, "msg": "driver_setup_change" })
    }

    #[test]
    fn without_a_flow_a_setup_completes_at_once() {
        let mut core = core_with(&[1]);
        let effects = core.handle(request(
            1,
            10,
            "setup_driver",
            Some(json!({ "setup_data": {} })),
        ));
        assert_eq!(summary(&effects), [ok(1, 10), setup_event(1)]);
        assert_eq!(
            data(&effects[1]),
            json!({ "event_type": "STOP", "state": "OK" })
        );

        // The request needs its data.
        let effects = core.handle(request(1, 11, "setup_driver", None));
        assert_eq!(summary(&effects)[0]["code"], 400);
    }

    #[test]
    fn a_bad_setup_request_does_not_quote_the_values() {
        // Setup data can hold a PIN or a password: an error answer names no value.
        let mut core = core_with_flow(None);
        let requests = [
            ("setup_driver", json!({ "setup_data": "pin-4711" })),
            (
                "setup_driver",
                json!({ "setup_data": { "pin": 4711 }, "reconfigure": "pin-4711" }),
            ),
            // No setup waits for data.
            (
                "set_driver_user_data",
                json!({ "input_values": { "password": "pin-4711" } }),
            ),
            (
                "set_driver_user_data",
                json!({ "input_values": "pin-4711" }),
            ),
            ("set_driver_user_data", json!({ "confirm": "pin-4711" })),
        ];
        for (id, (msg, data)) in (20..).zip(requests) {
            let effects = core.handle(request(1, id, msg, Some(data.clone())));
            assert_eq!(summary(&effects)[0]["code"], 400, "{msg} {data}");
            for effect in &effects {
                if let Effect::Send { message, .. } = effect {
                    let text = serde_json::to_string(message).unwrap();
                    assert!(!text.contains("4711"), "{text}");
                }
            }
        }
    }

    #[test]
    fn a_setup_request_starts_the_flow() {
        let mut core = core_with_flow(None);
        let request_data = json!({
            "reconfigure": true,
            "setup_data": { "address": "10.0.0.5" },
            "language": "de"
        });
        let effects = core.handle(request(1, 10, "setup_driver", Some(request_data)));
        assert_eq!(
            summary(&effects),
            [
                ok(1, 10),
                setup_event(1),
                json!({
                    "start_setup": 1, "reconfigure": true, "language": "de",
                    "values": { "address": "10.0.0.5" }
                })
            ]
        );
        assert_eq!(
            data(&effects[1]),
            json!({ "event_type": "SETUP", "state": "SETUP" })
        );
    }

    #[test]
    fn the_language_of_the_remote_is_used_if_the_request_has_none() {
        let mut core = core_with_flow(None);
        core.handle(response(
            1,
            3,
            "localization_cfg",
            json!({ "language_code": "fr" }),
        ));
        let effects = core.handle(request(
            1,
            10,
            "setup_driver",
            Some(json!({ "setup_data": {} })),
        ));
        let summary = summary(&effects);
        assert_eq!(summary[2]["language"], "fr");
        assert_eq!(summary[2]["reconfigure"], false);
    }

    #[test]
    fn the_flow_asks_for_input() {
        let mut core = core_with_flow(Some("0.20.0"));
        let setup = start_setup(&mut core);

        let effects = show(&mut core, setup, form(), None);
        assert_eq!(summary(&effects), [setup_event(1)]);
        let event = data(&effects[0]);
        assert_eq!(event["state"], "WAIT_USER_ACTION");
        assert_eq!(event["error"], Value::Null);
        assert_eq!(
            event["require_user_action"]["input"]["settings"][0]["id"],
            "pin"
        );

        let effects = user_data(&mut core, 1, json!({ "input_values": { "pin": "1234" } }));
        assert_eq!(
            summary(&effects),
            [
                ok(1, 20),
                json!({ "setup_reply": setup, "values": { "pin": "1234" } })
            ]
        );
    }

    #[test]
    fn the_flow_asks_for_confirmation() {
        for confirm in [true, false] {
            let mut core = core_with_flow(Some("0.20.0"));
            let setup = start_setup(&mut core);
            let page = Page::Confirmation(Confirmation::new("Sure?"));
            let effects = show(&mut core, setup, page, None);
            let event = data(&effects[0]);
            assert_eq!(event["state"], "WAIT_USER_ACTION");
            assert_eq!(
                event["require_user_action"],
                json!({ "confirmation": { "title": { "en": "Sure?" } } })
            );

            let effects = user_data(&mut core, 1, json!({ "confirm": confirm }));
            assert_eq!(
                summary(&effects),
                [
                    ok(1, 20),
                    json!({ "setup_reply": setup, "confirm": confirm })
                ]
            );
        }
    }

    #[test]
    fn asking_again_depends_on_the_api_version_of_the_remote() {
        let mut core = core_with_flow(Some("0.20.0"));
        let setup = start_setup(&mut core);
        let effects = show(&mut core, setup, form(), Some("Wrong PIN"));
        let event = data(&effects[0]);
        assert_eq!(event["state"], "WAIT_USER_ACTION");
        assert_eq!(event["error"], "INVALID_INPUT");
        assert_eq!(event["error_message"], json!({ "en": "Wrong PIN" }));
        assert_eq!(
            event["require_user_action"]["input"]["settings"]
                .as_array()
                .unwrap()
                .len(),
            1
        );

        // An older Remote, and one that did not report its version.
        for api in [Some("0.18.3"), None] {
            let mut core = core_with_flow(api);
            let setup = start_setup(&mut core);
            let effects = show(&mut core, setup, form(), Some("Wrong PIN"));
            let event = data(&effects[0]);
            assert_eq!(event["error"], Value::Null);
            assert_eq!(event["error_message"], Value::Null);
            let settings = &event["require_user_action"]["input"]["settings"];
            assert_eq!(
                settings[0]["field"],
                json!({ "label": { "value": { "en": "Wrong PIN" } } })
            );
            assert_eq!(settings[1]["id"], "pin");
            // The answer is taken as for any form.
            let effects = user_data(&mut core, 1, json!({ "input_values": { "pin": "1" } }));
            assert_eq!(summary(&effects)[0], ok(1, 20));
        }
    }

    #[test]
    fn a_confirmation_error_depends_on_the_api_version_of_the_remote() {
        let confirmation = || Page::Confirmation(Confirmation::new("Link").message("Press it."));
        let mut core = core_with_flow(Some("0.19.0"));
        let setup = start_setup(&mut core);
        let effects = show(&mut core, setup, confirmation(), Some("Not pressed"));
        let event = data(&effects[0]);
        assert_eq!(event["state"], "WAIT_USER_ACTION");
        assert_eq!(event["error"], "INVALID_INPUT");
        assert_eq!(event["error_message"], json!({ "en": "Not pressed" }));
        assert_eq!(
            event["require_user_action"]["confirmation"]["message1"],
            json!({ "en": "Press it." })
        );

        // An older Remote, and one that did not report its version.
        for api in [Some("0.18.3"), None] {
            let mut core = core_with_flow(api);
            let setup = start_setup(&mut core);
            let effects = show(&mut core, setup, confirmation(), Some("Not pressed"));
            let event = data(&effects[0]);
            assert_eq!(event["error"], Value::Null);
            assert_eq!(event["error_message"], Value::Null);
            assert_eq!(
                event["require_user_action"]["confirmation"]["message1"],
                json!({ "en": "Not pressed\n\nPress it." })
            );
            // The answer is taken as for any confirmation.
            let effects = user_data(&mut core, 1, json!({ "confirm": true }));
            assert_eq!(summary(&effects)[0], ok(1, 20));
        }
    }

    #[test]
    fn the_result_of_the_flow_ends_the_setup() {
        let mut core = core_with_flow(Some("0.20.0"));
        let setup = start_setup(&mut core);
        let effects = finish(&mut core, setup, Ok(()));
        assert_eq!(summary(&effects), [setup_event(1)]);
        assert_eq!(
            data(&effects[0]),
            json!({ "event_type": "STOP", "state": "OK" })
        );
        // It is over: nothing more is sent for it, and a new one can start.
        assert!(finish(&mut core, setup, Ok(())).is_empty());
        assert!(show(&mut core, setup, form(), None).is_empty());
        assert_eq!(start_setup(&mut core), setup + 1);
    }

    #[test]
    fn errors_are_sent_with_a_code_the_remote_understands() {
        let cases = [
            (SetupError::not_found("m"), "NOT_FOUND", "NOT_FOUND"),
            (
                SetupError::connection_refused("m"),
                "CONNECTION_REFUSED",
                "CONNECTION_REFUSED",
            ),
            (
                SetupError::authorization("m"),
                "AUTHORIZATION_ERROR",
                "AUTHORIZATION_ERROR",
            ),
            (SetupError::timeout("m"), "TIMEOUT", "TIMEOUT"),
            (SetupError::invalid_input("m"), "INVALID_INPUT", "OTHER"),
            (
                SetupError::already_configured(),
                "ALREADY_CONFIGURED",
                "OTHER",
            ),
            (SetupError::not_supported(), "NOT_SUPPORTED", "OTHER"),
            (SetupError::aborted(), "OTHER", "OTHER"),
            (SetupError::other("m"), "OTHER", "OTHER"),
        ];
        for (error, modern, old) in cases {
            for (api, code) in [(Some("0.19.0"), modern), (Some("0.18.9"), old), (None, old)] {
                let mut core = core_with_flow(api);
                let setup = start_setup(&mut core);
                let effects = finish(&mut core, setup, Err(error.clone()));
                let event = data(&effects[0]);
                assert_eq!(event["event_type"], "STOP");
                assert_eq!(event["state"], "ERROR");
                assert_eq!(event["error"], code, "{error} for {api:?}");
                let message = error.message().map(|_| json!({ "en": "m" }));
                assert_eq!(event["error_message"], message.unwrap_or(Value::Null));
            }
        }
    }

    #[test]
    fn progress_is_shown_only_while_the_flow_works() {
        let mut core = core_with_flow(None);
        let setup = start_setup(&mut core);
        let progress = |core: &mut Core, setup| core.handle(Input::SetupProgress { setup });

        let effects = progress(&mut core, setup);
        assert_eq!(summary(&effects), [setup_event(1)]);
        assert_eq!(
            data(&effects[0]),
            json!({ "event_type": "SETUP", "state": "SETUP" })
        );

        show(&mut core, setup, form(), None);
        assert!(progress(&mut core, setup).is_empty());
        user_data(&mut core, 1, json!({ "input_values": {} }));
        assert_eq!(progress(&mut core, setup).len(), 1);
        assert!(progress(&mut core, setup + 1).is_empty());
    }

    #[test]
    fn a_setup_is_aborted_by_the_remote() {
        // By the event, by the end of the connection, and by starting over.
        for abort in ["event", "disconnect", "restart"] {
            let mut core = core_with_flow(Some("0.20.0"));
            let setup = start_setup(&mut core);
            show(&mut core, setup, form(), None);

            let effects = match abort {
                "event" => core.handle(event(1, "abort_driver_setup")),
                "disconnect" => core.handle(Input::Disconnected { conn: 1 }),
                _ => core.handle(request(
                    1,
                    11,
                    "setup_driver",
                    Some(json!({ "setup_data": {} })),
                )),
            };
            assert_eq!(
                summary(&effects)[0],
                json!({ "abort_setup": setup }),
                "{abort}"
            );
            if abort == "restart" {
                // Answered at once; the new flow waits for the old one to end.
                assert_eq!(summary(&effects)[1..], [ok(1, 11), setup_event(1)]);
            } else {
                assert_eq!(effects.len(), 1);
            }
            // The flow that was aborted is not heard anymore.
            assert!(show(&mut core, setup, form(), None).is_empty());
            let effects = finish(&mut core, setup, Err(SetupError::aborted()));
            if abort == "restart" {
                assert_eq!(summary(&effects)[0]["start_setup"], setup + 1);
            } else {
                assert!(effects.is_empty());
            }
        }

        // An abort without a setup, or by another Remote, does nothing.
        let mut core = core_with_flow(None);
        assert!(core.handle(event(1, "abort_driver_setup")).is_empty());
        let setup = start_setup(&mut core);
        assert!(core.handle(event(2, "abort_driver_setup")).is_empty());
        assert_eq!(finish(&mut core, setup, Ok(())).len(), 1);
    }

    #[test]
    fn a_new_flow_waits_for_the_aborted_one() {
        let mut core = core_with_flow(Some("0.20.0"));
        let first = start_setup(&mut core);
        core.handle(event(1, "abort_driver_setup"));

        // Another Remote starts a setup while the aborted flow still runs.
        let start = |core: &mut Core, conn, req_id| {
            let data = Some(json!({ "setup_data": {} }));
            core.handle(request(conn, req_id, "setup_driver", data))
        };
        let effects = start(&mut core, 2, 10);
        assert_eq!(summary(&effects), [ok(2, 10), setup_event(2)]);
        // Nothing to answer yet, and no flow to abort when it is aborted itself.
        let effects = user_data(&mut core, 2, json!({ "input_values": {} }));
        assert_eq!(summary(&effects)[0]["code"], 400);
        assert!(core.handle(event(2, "abort_driver_setup")).is_empty());

        // Started over, it waits again; the old flow's end starts it.
        start(&mut core, 2, 11);
        let effects = finish(&mut core, first, Err(SetupError::aborted()));
        let second = first + 2;
        assert_eq!(summary(&effects)[0]["start_setup"], second);
        // From now on it is the running setup.
        assert_eq!(summary(&show(&mut core, second, form(), None)).len(), 1);
        assert_eq!(finish(&mut core, second, Ok(())).len(), 1);
        // The next setup starts at once.
        start_setup(&mut core);
    }

    #[test]
    fn a_setup_times_out() {
        let mut core = core_with_flow(Some("0.20.0"));
        let setup = start_setup(&mut core);
        show(&mut core, setup, form(), None);

        let effects = core.handle(Input::SetupTimedOut { setup });
        assert_eq!(
            summary(&effects),
            [setup_event(1), json!({ "abort_setup": setup })]
        );
        assert_eq!(
            data(&effects[0]),
            json!({ "event_type": "STOP", "state": "ERROR", "error": "TIMEOUT" })
        );
        // The flow's result after the timeout is not sent, and a second timeout does nothing.
        assert!(core.handle(Input::SetupTimedOut { setup }).is_empty());
        assert!(finish(&mut core, setup, Err(SetupError::aborted())).is_empty());
    }

    #[test]
    fn one_setup_runs_at_a_time() {
        let mut core = core_with_flow(None);
        let setup = start_setup(&mut core);
        show(&mut core, setup, form(), None);

        let effects = core.handle(request(
            2,
            10,
            "setup_driver",
            Some(json!({ "setup_data": {} })),
        ));
        assert_eq!(
            summary(&effects),
            [json!({ "to": 2, "msg": "result", "req_id": 10, "code": 503 })]
        );
        // The first setup goes on.
        let effects = user_data(&mut core, 1, json!({ "input_values": {} }));
        assert_eq!(summary(&effects)[0], ok(1, 20));
    }

    #[test]
    fn unexpected_user_data_is_rejected() {
        let bad_request = |conn| json!({ "to": conn, "msg": "result", "req_id": 20, "code": 400 });
        let mut core = core_with_flow(None);
        // No setup.
        assert_eq!(
            summary(&user_data(&mut core, 1, json!({ "confirm": true }))),
            [bad_request(1)]
        );

        // No page shown yet; the wrong kind of data; invalid data; another Remote; twice.
        let setup = start_setup(&mut core);
        assert_eq!(
            summary(&user_data(&mut core, 1, json!({ "confirm": true }))),
            [bad_request(1)]
        );
        show(&mut core, setup, form(), None);
        assert_eq!(
            summary(&user_data(&mut core, 1, json!({ "confirm": true }))),
            [bad_request(1)]
        );
        assert_eq!(
            summary(&user_data(&mut core, 1, json!({ "values": 1 }))),
            [bad_request(1)]
        );
        let values = json!({ "input_values": {} });
        assert_eq!(
            summary(&user_data(&mut core, 2, values.clone())),
            [bad_request(2)]
        );
        assert_eq!(
            summary(&user_data(&mut core, 1, values.clone()))[0],
            ok(1, 20)
        );
        assert_eq!(summary(&user_data(&mut core, 1, values)), [bad_request(1)]);
    }

    #[test]
    fn user_data_with_fields_of_a_newer_remote_is_taken() {
        let mut core = core_with_flow(None);
        let setup = start_setup(&mut core);
        show(&mut core, setup, form(), None);
        let values = json!({ "input_values": { "host": "10.0.0.5" }, "page": 2 });
        assert_eq!(summary(&user_data(&mut core, 1, values))[0], ok(1, 20));
    }

    #[test]
    fn null_entity_ids_are_no_ids() {
        let mut core = core_with(&[1]);
        add(&mut core, Switch::entity("a", "A"));
        let effects = core.handle(request(
            1,
            5,
            "subscribe_events",
            Some(json!({ "entity_ids": null })),
        ));
        assert_eq!(summary(&effects)[0]["code"], 200);
        let effects = update(&mut core, "a", json!({ "state": "ON" }));
        assert_eq!(changes(&effects).len(), 1);
    }

    #[test]
    fn api_versions_are_compared_by_major_and_minor() {
        let at_least_0_19 = |api: Option<&str>| core_with_flow(api).api_at_least(1, 0, 19);
        assert!(at_least_0_19(Some("0.19.0")));
        assert!(at_least_0_19(Some("0.20.0-beta")));
        assert!(at_least_0_19(Some("1.0")));
        assert!(!at_least_0_19(Some("0.18.12")));
        assert!(!at_least_0_19(Some("0.9.2")));
        assert!(!at_least_0_19(Some("nonsense")));
        assert!(!at_least_0_19(None));
    }

    #[test]
    fn releases_are_compared_without_their_suffix() {
        let at_least = |version| release_at_least(version, [0, 88, 2]);
        assert!(at_least(Some("0.88.2")));
        assert!(at_least(Some("0.88.2-bt")));
        assert!(at_least(Some("0.88.10+build.7")));
        assert!(at_least(Some("0.89")));
        assert!(at_least(Some("1")));
        assert!(!at_least(Some("0.88.1-bt")));
        assert!(!at_least(Some("0.9.3")));
        assert!(!at_least(Some("0.88.2.1")));
        assert!(!at_least(Some("v0.88.2")));
        assert!(!at_least(Some("")));
        assert!(!at_least(None));
    }

    #[test]
    fn setup_pages_wait_after_an_answer_for_an_older_remote() {
        let delay = |version: Option<Value>| {
            let mut core = core_with_flow(None);
            if let Some(version) = version {
                core.handle(response(1, 1, "version", version));
            }
            core.handle(request(
                1,
                10,
                "setup_driver",
                Some(json!({ "setup_data": {} })),
            ))
            .into_iter()
            .find_map(|effect| match effect {
                Effect::StartSetup { request, .. } => Some(request.page_delay),
                _ => None,
            })
            .unwrap()
        };
        let older = json!({ "api": "0.20.0", "core": "0.88.1-bt", "os": "2.14.3" });
        assert_eq!(delay(Some(older)), SETUP_PAGE_DELAY);
        assert_eq!(delay(None), SETUP_PAGE_DELAY);
        let core = json!({ "core": "0.88.2-bt", "os": "2.14.3" });
        assert_eq!(delay(Some(core)), Duration::ZERO);
        let firmware = json!({ "core": "0.88.1", "os": "2.15.0" });
        assert_eq!(delay(Some(firmware)), Duration::ZERO);
    }

    // ---- voice ---------------------------------------------------------------------------

    use crate::entity::VoiceAssistant;
    use crate::voice::SampleFormat;

    /// A core with the Remotes 1 and 2 and the voice assistant `va`.
    fn core_with_voice() -> Core {
        let mut core = core_with(&[1, 2]);
        let entity = VoiceAssistant::entity("va", "Assistant");
        core.add_entity(entity.def, entity.attributes, T, None, true)
            .unwrap();
        core
    }

    fn voice_command(core: &mut Core, conn: ConnId, cmd_id: &str, params: Value) -> Vec<Effect> {
        let command = json!({ "entity_id": "va", "cmd_id": cmd_id, "params": params });
        core.handle(request(conn, 30, "entity_command", Some(command)))
    }

    /// Starts a voice session of Remote 1 with the session id 8 and returns its id.
    fn start_voice(core: &mut Core) -> u64 {
        let effects = voice_command(core, 1, "voice_start", json!({ "session_id": 8 }));
        match effects.last() {
            Some(Effect::StartVoice { session, .. }) => *session,
            other => panic!("the session does not start: {other:?}"),
        }
    }

    fn frame(core: &mut Core, conn: ConnId, frame: VoiceFrame) -> Vec<Effect> {
        core.handle(Input::VoiceFrame { conn, frame })
    }

    fn report(core: &mut Core, session: u64, report: VoiceReport) -> Vec<Effect> {
        core.handle(Input::VoiceEvent { session, report })
    }

    fn voice_finished(
        core: &mut Core,
        session: u64,
        result: Result<(), VoiceError>,
    ) -> Vec<Effect> {
        core.handle(Input::VoiceFinished { session, result })
    }

    /// The data of the `assistant_event` that is the first of the effects.
    fn assistant_event(effects: &[Effect]) -> Value {
        assert_eq!(
            summary(effects)[0],
            json!({ "to": 1, "msg": "assistant_event" })
        );
        data(&effects[0])
    }

    #[test]
    fn a_voice_command_starts_a_session() {
        let mut core = core_with_voice();
        let effects = voice_command(&mut core, 1, "voice_start", json!({ "session_id": 8 }));
        assert_eq!(
            summary(&effects),
            [
                ok(1, 30),
                json!({
                    "start_voice": 1, "entity": "va", "session_id": 8, "sample_rate": 16000,
                    "profile": null, "speech": false, "timeout": 30
                })
            ]
        );
        voice_finished(&mut core, 1, Ok(()));

        let params = json!({
            "session_id": 9,
            "audio_cfg": { "channels": 1, "sample_rate": 8000, "sample_format": "I16" },
            "speech_response": true, "timeout": 12, "profile_id": "de"
        });
        let effects = voice_command(&mut core, 1, "voice_start", params);
        assert_eq!(
            summary(&effects)[1],
            json!({
                "start_voice": 2, "entity": "va", "session_id": 9, "sample_rate": 8000,
                "profile": "de", "speech": true, "timeout": 12
            })
        );
    }

    #[test]
    fn invalid_voice_commands_are_rejected() {
        let mut core = core_with_voice();
        let code = |effects: &[Effect]| {
            assert_eq!(effects.len(), 1, "{effects:?}");
            summary(effects)[0]["code"].clone()
        };
        assert_eq!(
            code(&voice_command(&mut core, 1, "voice_start", json!({}))),
            400
        );
        let unknown_format = json!({ "session_id": 8, "audio_cfg": { "sample_format": "MP3" } });
        assert_eq!(
            code(&voice_command(&mut core, 1, "voice_start", unknown_format)),
            400
        );
        assert_eq!(code(&voice_command(&mut core, 1, "on", json!({}))), 501);

        // One session per entity: another Remote has to wait.
        start_voice(&mut core);
        let another = |session_id: u32| json!({ "session_id": session_id });
        assert_eq!(
            code(&voice_command(&mut core, 2, "voice_start", another(1))),
            503
        );
    }

    #[test]
    fn a_second_voice_start_of_the_same_remote_replaces_the_session() {
        let mut core = core_with_voice();
        let old = start_voice(&mut core);
        let effects = voice_command(&mut core, 1, "voice_start", json!({ "session_id": 9 }));
        let summary = summary(&effects);
        assert_eq!(summary[0], json!({ "abort_voice": old }), "{summary:?}");
        assert_eq!(summary[1]["code"], 200, "{summary:?}");
        assert!(summary[2].get("start_voice").is_some(), "{summary:?}");
        // The old session sends nothing more.
        let late = core.handle(Input::VoiceFinished {
            session: old,
            result: Ok(()),
        });
        assert!(late.is_empty(), "{late:?}");
    }

    #[test]
    fn the_remote_is_told_once_that_the_driver_is_ready() {
        let mut core = core_with_voice();
        let session = start_voice(&mut core);
        let effects = report(&mut core, session, VoiceReport::Ready);
        assert_eq!(
            assistant_event(&effects),
            json!({ "type": "ready", "entity_id": "va", "session_id": 8 })
        );
        assert!(report(&mut core, session, VoiceReport::Ready).is_empty());
    }

    #[test]
    fn audio_reaches_the_session_of_its_remote() {
        let mut core = core_with_voice();
        let session = start_voice(&mut core);
        let data = |bytes: &'static [u8]| VoiceFrame::Data {
            session_id: 8,
            samples: Bytes::from_static(bytes),
        };

        let begin = VoiceFrame::Begin {
            session_id: 8,
            audio: Announced::Format(AudioConfig::default()),
        };
        assert!(frame(&mut core, 1, begin).is_empty());
        let effects = frame(&mut core, 1, data(&[1, 2]));
        assert_eq!(
            summary(&effects),
            [json!({ "voice_audio": session, "chunk": [1, 2] })]
        );
        let effects = frame(&mut core, 1, VoiceFrame::End { session_id: 8 });
        assert_eq!(
            summary(&effects),
            [json!({ "voice_audio": session, "chunk": null })]
        );

        // Another Remote, and another session id: not this session.
        assert!(frame(&mut core, 2, data(&[3])).is_empty());
        let other = VoiceFrame::Data {
            session_id: 9,
            samples: Bytes::from_static(&[3]),
        };
        assert!(frame(&mut core, 1, other).is_empty());
    }

    #[test]
    fn the_announced_audio_format_is_checked() {
        let other = AudioConfig::new(1, 8000, SampleFormat::I16);
        for (announced, accepted) in [
            (Announced::Nothing, true),
            (Announced::Format(AudioConfig::default()), true),
            (Announced::Format(other), false),
            (Announced::Unknown, false),
        ] {
            let mut core = core_with_voice();
            let session = start_voice(&mut core);
            let begin = VoiceFrame::Begin {
                session_id: 8,
                audio: announced,
            };
            let effects = frame(&mut core, 1, begin);
            if accepted {
                assert!(effects.is_empty(), "{announced:?}");
                continue;
            }
            let event = assistant_event(&effects);
            assert_eq!(event["type"], "error");
            assert_eq!(event["data"]["code"], "INVALID_AUDIO");
            assert_eq!(summary(&effects)[1], json!({ "abort_voice": session }));
            // The session is over.
            let data = VoiceFrame::Data {
                session_id: 8,
                samples: Bytes::from_static(&[1]),
            };
            assert!(frame(&mut core, 1, data).is_empty());
        }
    }

    #[test]
    fn the_handler_reports_what_the_assistant_did() {
        let mut core = core_with_voice();
        let session = start_voice(&mut core);

        let transcript = VoiceReport::Transcript("lights on".into());
        assert_eq!(
            assistant_event(&report(&mut core, session, transcript)),
            json!({
                "type": "stt_response", "entity_id": "va", "session_id": 8,
                "data": { "text": "lights on" }
            })
        );
        let text = VoiceReport::Text {
            success: true,
            text: "Done".into(),
        };
        assert_eq!(
            assistant_event(&report(&mut core, session, text))["data"],
            json!({ "success": true, "text": "Done" })
        );
        let speech = VoiceReport::Speech {
            url: "http://host/a.mp3".into(),
            mime_type: "audio/mpeg".into(),
        };
        let event = assistant_event(&report(&mut core, session, speech));
        assert_eq!(event["type"], "speech_response");
        assert_eq!(
            event["data"],
            json!({ "url": "http://host/a.mp3", "mime_type": "audio/mpeg" })
        );
    }

    #[test]
    fn the_result_of_the_handler_ends_the_session() {
        let mut core = core_with_voice();
        let session = start_voice(&mut core);
        let effects = voice_finished(&mut core, session, Ok(()));
        assert_eq!(
            assistant_event(&effects),
            json!({ "type": "finished", "entity_id": "va", "session_id": 8 })
        );
        // It is over: nothing more is sent for it, and a new one can start.
        assert!(voice_finished(&mut core, session, Ok(())).is_empty());
        assert!(report(&mut core, session, VoiceReport::Ready).is_empty());

        let errors = [
            (VoiceError::service_unavailable("m"), "SERVICE_UNAVAILABLE"),
            (VoiceError::invalid_audio("m"), "INVALID_AUDIO"),
            (VoiceError::no_text_recognized("m"), "NO_TEXT_RECOGNIZED"),
            (VoiceError::intent_failed("m"), "INTENT_FAILED"),
            (VoiceError::tts_failed("m"), "TTS_FAILED"),
            (VoiceError::timeout("m"), "TIMEOUT"),
            (VoiceError::unexpected("m"), "UNEXPECTED_ERROR"),
        ];
        for (error, code) in errors {
            let session = start_voice(&mut core);
            let event = assistant_event(&voice_finished(&mut core, session, Err(error)));
            assert_eq!(event["type"], "error");
            assert_eq!(event["data"], json!({ "code": code, "message": "m" }));
        }
    }

    #[test]
    fn audio_that_is_not_read_ends_the_session() {
        let mut core = core_with_voice();
        let session = start_voice(&mut core);
        let effects = core.handle(Input::VoiceOverflow { session });
        assert_eq!(
            assistant_event(&effects)["data"]["code"],
            "UNEXPECTED_ERROR"
        );
        assert_eq!(summary(&effects)[1], json!({ "abort_voice": session }));
        assert!(core.voice.is_empty());
    }

    #[test]
    fn a_session_ends_with_its_remote() {
        let mut core = core_with_voice();
        let session = start_voice(&mut core);
        // Another connection that ends does not matter.
        assert!(core.handle(Input::Disconnected { conn: 3 }).is_empty());
        let effects = core.handle(Input::Disconnected { conn: 1 });
        assert_eq!(summary(&effects), [json!({ "abort_voice": session })]);
        // The handler that returns later is not heard, and the entity is free again.
        assert!(voice_finished(&mut core, session, Err(VoiceError::aborted())).is_empty());
        let effects = voice_command(&mut core, 2, "voice_start", json!({ "session_id": 8 }));
        assert_eq!(summary(&effects)[0], ok(2, 30));
    }

    // ---- media browsing ------------------------------------------------------------------

    use crate::entity::MediaPlayer;
    use crate::media::{BrowseRequest, Paging};

    /// A core with Remote 1 and the media players `mp` (with a browser) and `plain`.
    fn core_with_media() -> Core {
        let mut core = core_with(&[1]);
        add(&mut core, MediaPlayer::entity("mp", "Player"));
        add(&mut core, MediaPlayer::entity("plain", "Plain"));
        core.set_browsable("mp");
        core
    }

    #[test]
    fn browse_and_search_requests_go_to_the_media_browser() {
        let mut core = core_with_media();
        let effects = core.handle(request(
            1,
            4,
            "browse_media",
            Some(json!({ "entity_id": "mp" })),
        ));
        assert_eq!(
            summary(&effects),
            [json!({ "browse": "mp", "from": 1, "req_id": 4, "search": false })]
        );
        let Effect::Browse { query, .. } = &effects[0] else {
            panic!("a browse effect");
        };
        let MediaQuery::Browse(BrowseRequest {
            media_id, paging, ..
        }) = query
        else {
            panic!("a browse request");
        };
        assert_eq!((media_id, paging.page, paging.limit), (&None, 1, 10));

        let search =
            json!({ "entity_id": "mp", "query": "miles", "paging": { "page": 2, "limit": 5 } });
        let effects = core.handle(request(1, 5, "search_media", Some(search)));
        assert_eq!(
            summary(&effects),
            [json!({ "browse": "mp", "from": 1, "req_id": 5, "search": true })]
        );
        let Effect::Browse {
            query: MediaQuery::Search(search),
            ..
        } = &effects[0]
        else {
            panic!("a search request");
        };
        assert_eq!(search.query, "miles");
        assert_eq!(search.paging, Paging { page: 2, limit: 5 });
    }

    #[test]
    fn invalid_browse_requests_are_answered() {
        let mut core = core_with_media();
        let cases = [
            ("browse_media", json!({ "entity_id": "nothing" }), 404),
            ("browse_media", json!({ "entity_id": "plain" }), 501),
            (
                "search_media",
                json!({ "entity_id": "plain", "query": "x" }),
                501,
            ),
            ("browse_media", json!({}), 400),
            ("search_media", json!({ "entity_id": "mp" }), 400),
            (
                "browse_media",
                json!({ "entity_id": "mp", "paging": { "page": 0 } }),
                400,
            ),
        ];
        for (msg, data, code) in cases {
            let effects = core.handle(request(1, 4, msg, Some(data)));
            assert_eq!(
                summary(&effects),
                [json!({ "to": 1, "msg": "result", "req_id": 4, "code": code })],
                "{msg}"
            );
        }
    }

    #[test]
    fn the_answer_of_a_browser_is_the_response() {
        let mut core = core_with_media();
        let finished = |core: &mut Core, result| {
            core.handle(Input::MediaFinished {
                conn: 1,
                req_id: 4,
                result,
            })
        };

        let answer =
            json!({ "media": { "media_id": "root", "title": "Library" }, "pagination": {} });
        let effects = finished(&mut core, Ok(MediaAnswer::Browse(answer.clone())));
        assert_eq!(
            summary(&effects),
            [json!({ "to": 1, "msg": "media_browse", "req_id": 4, "code": 200 })]
        );
        assert_eq!(data(&effects[0]), answer);

        let answer = json!({ "media": [], "pagination": {} });
        let effects = finished(&mut core, Ok(MediaAnswer::Search(answer)));
        assert_eq!(summary(&effects)[0]["msg"], "media_search");

        let effects = finished(&mut core, Err(CommandError::Timeout));
        assert_eq!(
            summary(&effects),
            [json!({ "to": 1, "msg": "result", "req_id": 4, "code": 408 })]
        );
        // The Remote is gone: nothing to answer.
        core.handle(Input::Disconnected { conn: 1 });
        assert!(finished(&mut core, Err(CommandError::Timeout)).is_empty());
    }

    mod properties {
        use proptest::prelude::*;

        use super::*;
        use crate::strategies::json;

        /// The requests and events of the Integration API, and some it does not have.
        const NAMES: [&str; 22] = [
            "auth",
            "get_driver_version",
            "get_driver_metadata",
            "get_device_state",
            "get_available_entities",
            "get_entity_states",
            "subscribe_events",
            "unsubscribe_events",
            "entity_command",
            "setup_driver",
            "set_driver_user_data",
            "browse_media",
            "search_media",
            "voice_start",
            "connect",
            "disconnect",
            "enter_standby",
            "exit_standby",
            "abort_driver_setup",
            "get_supported_entity_types",
            "unknown_request",
            "",
        ];

        #[derive(Debug, Clone)]
        enum Sent {
            Request(String, Option<Value>),
            Event(String, Option<Value>),
            Response(u32, String, u16, Option<Value>),
        }

        fn sent() -> impl Strategy<Value = Sent> {
            let name = prop::sample::select(NAMES.as_slice()).prop_map(str::to_owned);
            let data = prop::option::of(json());
            prop_oneof![
                3 => (name.clone(), data.clone()).prop_map(|(n, d)| Sent::Request(n, d)),
                1 => (name.clone(), data.clone()).prop_map(|(n, d)| Sent::Event(n, d)),
                1 => (0u32..8, name, any::<u16>(), data)
                    .prop_map(|(id, n, code, d)| Sent::Response(id, n, code, d)),
            ]
        }

        proptest! {
            /// Whatever an authenticated Remote sends, the engine does not panic, does not close
            /// the connection, and answers a request at most once.
            #[test]
            fn any_message_of_a_remote_is_handled(messages in prop::collection::vec(sent(), 1..24)) {
                let conn = 1;
                let mut core = core_with(&[conn]);
                for (id, sent) in (100u32..).zip(messages) {
                    let message = match sent {
                        Sent::Request(msg, data) => Incoming::Request { id, msg, data },
                        Sent::Event(msg, data) => Incoming::Event { msg, data },
                        Sent::Response(req_id, msg, code, data) => {
                            Incoming::Response { req_id, msg, code, data }
                        }
                    };
                    let effects = core.handle(Input::Message { conn, message });
                    let closed = effects.iter().any(|e| matches!(e, Effect::Close { .. }));
                    prop_assert!(!closed, "{:?}", summary(&effects));
                    let answers = summary(&effects)
                        .into_iter()
                        .filter(|s| s["to"] == conn && s["req_id"] == id)
                        .count();
                    prop_assert!(answers <= 1, "{:?}", summary(&effects));
                }
            }
        }

        // ---- with entities and a device ------------------------------------------------------

        /// The entities of the model: two of the device `tv`, one on its own, and an id that
        /// is no entity.
        const IDS: [&str; 4] = ["media_player.tv", "switch.tv", "switch.lamp", "switch.none"];
        const TV: [&str; 2] = ["media_player.tv", "switch.tv"];
        const CONNS: [ConnId; 2] = [1, 2];

        #[derive(Debug, Clone)]
        enum Step {
            /// Subscribes to the ids, all with none.
            Subscribe(ConnId, Vec<&'static str>),
            Unsubscribe(ConnId, Vec<&'static str>),
            ReadStates(ConnId),
            Event(ConnId, &'static str),
            /// The driver reports attributes of an entity.
            Update(&'static str, Value),
            Connection(DeviceConnection),
        }

        fn ids() -> impl Strategy<Value = Vec<&'static str>> {
            prop::collection::vec(prop::sample::select(IDS.as_slice()), 0..3)
        }

        fn update() -> impl Strategy<Value = (&'static str, Value)> {
            let on_off = prop::sample::select(["ON", "OFF"].as_slice());
            let switch = (
                prop::sample::select(["switch.tv", "switch.lamp"].as_slice()),
                on_off,
            )
                .prop_map(|(id, state)| (id, json!({ "state": state })));
            let player = (
                prop::sample::select(["PLAYING", "PAUSED"].as_slice()),
                prop::option::of(0u32..3),
                prop::option::of(0u8..3),
            )
                .prop_map(|(state, position, volume)| {
                    let mut attributes = json!({ "state": state });
                    if let Some(position) = position {
                        attributes["media_position"] = json!(position);
                    }
                    if let Some(volume) = volume {
                        attributes["volume"] = json!(volume);
                    }
                    ("media_player.tv", attributes)
                });
            prop_oneof![switch, player]
        }

        fn step() -> impl Strategy<Value = Step> {
            let conn = prop::sample::select(CONNS.as_slice());
            let events = ["enter_standby", "exit_standby", "connect", "disconnect"];
            let connections = [
                DeviceConnection::Connected,
                DeviceConnection::Connecting,
                DeviceConnection::Disconnected,
                DeviceConnection::Unreachable,
            ];
            prop_oneof![
                2 => (conn.clone(), ids()).prop_map(|(c, ids)| Step::Subscribe(c, ids)),
                1 => (conn.clone(), ids()).prop_map(|(c, ids)| Step::Unsubscribe(c, ids)),
                2 => conn.clone().prop_map(Step::ReadStates),
                3 => (conn, prop::sample::select(events.to_vec()))
                    .prop_map(|(c, e)| Step::Event(c, e)),
                4 => update().prop_map(|(id, attributes)| Step::Update(id, attributes)),
                1 => prop::sample::select(connections.to_vec()).prop_map(Step::Connection),
            ]
        }

        /// What a Remote did, and what it knows of the entities from what it received.
        #[derive(Debug, Default)]
        struct RemoteModel {
            standby: bool,
            disconnected: bool,
            read_states: bool,
            subscribed: BTreeSet<&'static str>,
            known: BTreeMap<String, Map<String, Value>>,
        }

        impl RemoteModel {
            fn subscribe(&mut self, ids: &[&'static str]) {
                match ids {
                    [] => self.subscribed.extend(IDS),
                    ids => self.subscribed.extend(ids),
                }
            }

            fn unsubscribe(&mut self, ids: &[&'static str]) {
                match ids {
                    [] => self.subscribed.clear(),
                    ids => ids.iter().for_each(|id| {
                        self.subscribed.remove(id);
                    }),
                }
            }

            /// Whether the Remote uses the entities it subscribed to.
            fn uses(&self) -> bool {
                !self.standby && !self.disconnected
            }
        }

        /// A core with the entities of the model and two authenticated Remotes.
        fn core_with_entities() -> Core {
            use crate::entity::MediaPlayer;
            let mut core = core_with(&CONNS);
            core.add_device("tv".into(), T).unwrap();
            add_to(
                &mut core,
                "tv",
                MediaPlayer::entity("media_player.tv", "TV"),
            );
            add_to(&mut core, "tv", Switch::entity("switch.tv", "TV power"));
            add(&mut core, Switch::entity("switch.lamp", "Lamp"));
            core
        }

        proptest! {
            /// Whatever Remotes and the driver do, each Remote that read the states and is
            /// awake knows the current attributes of every entity it subscribed to; it gets
            /// changes only of entities it subscribed to and only while awake; each request is
            /// answered once; and the device is wanted while an awake, connected Remote
            /// subscribes to one of its entities.
            #[test]
            fn remotes_and_the_driver_agree_on_the_entities(steps in prop::collection::vec(step(), 1..40)) {
                let mut core = core_with_entities();
                let mut remotes: BTreeMap<ConnId, RemoteModel> =
                    CONNS.iter().map(|&c| (c, RemoteModel::default())).collect();
                let mut wanted = false;
                for (id, step) in (100u32..).zip(steps) {
                    let ids = |ids: &[&str]| Some(json!({ "entity_ids": ids }));
                    // The input, and the Remote that sent a request.
                    let (input, asked) = match &step {
                        Step::Subscribe(c, list) => (request(*c, id, "subscribe_events", ids(list)), Some(*c)),
                        Step::Unsubscribe(c, list) => (request(*c, id, "unsubscribe_events", ids(list)), Some(*c)),
                        Step::ReadStates(c) => (request(*c, id, "get_entity_states", None), Some(*c)),
                        Step::Event(c, name) => (event(*c, name), None),
                        Step::Update(entity, attributes) => (
                            Input::UpdateEntity {
                                id: (*entity).to_owned(),
                                instance: T,
                                attributes: attributes.as_object().unwrap().clone(),
                            },
                            None,
                        ),
                        Step::Connection(c) => (
                            Input::SetConnection { device: "tv".into(), instance: T, connection: *c },
                            None,
                        ),
                    };
                    // A request in standby first ends the standby and sends what was missed,
                    // with the subscriptions from before the request.
                    let before: BTreeMap<ConnId, BTreeSet<&str>> =
                        remotes.iter().map(|(c, r)| (*c, r.subscribed.clone())).collect();
                    // The model after the step: a request or `connect` ends a standby.
                    if let Some(c) = asked {
                        remotes.get_mut(&c).unwrap().standby = false;
                    }
                    match &step {
                        Step::Subscribe(c, list) => remotes.get_mut(c).unwrap().subscribe(list),
                        Step::Unsubscribe(c, list) => remotes.get_mut(c).unwrap().unsubscribe(list),
                        Step::ReadStates(c) => remotes.get_mut(c).unwrap().read_states = true,
                        Step::Event(c, name) => {
                            let remote = remotes.get_mut(c).unwrap();
                            match *name {
                                "enter_standby" => remote.standby = true,
                                "exit_standby" => remote.standby = false,
                                "connect" => (remote.standby, remote.disconnected) = (false, false),
                                _ => remote.disconnected = true,
                            }
                        }
                        Step::Update(..) | Step::Connection(_) => {}
                    }

                    let effects = core.handle(input);
                    let mut answers = 0;
                    for effect in &effects {
                        match effect {
                            Effect::Send { conn, message } => {
                                let message = serde_json::to_value(message).unwrap();
                                let remote = remotes.get_mut(conn).unwrap();
                                if Some(*conn) == asked && message["req_id"] == id {
                                    answers += 1;
                                }
                                if message["msg"] == "entity_change" {
                                    let data = &message["msg_data"];
                                    let entity = data["entity_id"].as_str().unwrap();
                                    let subscribed = remote.subscribed.contains(entity)
                                        || before[conn].contains(entity);
                                    prop_assert!(subscribed, "{step:?}: {message}");
                                    prop_assert!(!remote.standby, "{step:?}: {message}");
                                    let known = remote.known.entry(entity.to_owned()).or_default();
                                    known.extend(data["attributes"].as_object().unwrap().clone());
                                } else if message["msg"] == "entity_states" {
                                    for state in message["msg_data"].as_array().unwrap() {
                                        let entity = state["entity_id"].as_str().unwrap().to_owned();
                                        let attributes = state["attributes"].as_object().unwrap().clone();
                                        remote.known.insert(entity, attributes);
                                    }
                                }
                            }
                            Effect::Use { device, wanted: Some(now), .. } => {
                                prop_assert_eq!(device.as_str(), "tv");
                                wanted = *now;
                            }
                            _ => {}
                        }
                    }
                    if asked.is_some() {
                        prop_assert_eq!(answers, 1, "{:?}: {:?}", step, summary(&effects));
                    }

                    for (conn, remote) in &remotes {
                        if remote.standby || !remote.read_states {
                            continue;
                        }
                        for entity in &remote.subscribed {
                            let Some(record) = core.entities.get(*entity) else {
                                continue;
                            };
                            // An entity without attributes yet is sent with none, and without a
                            // state yet, as `UNKNOWN` when its device is back from unreachable.
                            let unknown = |mut attributes: Map<String, Value>| {
                                attributes.entry(STATE).or_insert(UNKNOWN.into());
                                attributes
                            };
                            let current = unknown(effective(&core.devices, record));
                            let known = unknown(remote.known.get(*entity).cloned().unwrap_or_default());
                            prop_assert_eq!(
                                known,
                                current,
                                "Remote {} after {:?}",
                                conn,
                                step
                            );
                        }
                    }
                    let uses_tv = remotes.values().any(|remote| {
                        remote.uses() && TV.iter().any(|entity| remote.subscribed.contains(entity))
                    });
                    prop_assert_eq!(wanted, uses_tv, "after {:?}", step);
                }
            }
        }
    }

    #[cfg(feature = "artwork")]
    mod artwork {
        use super::*;

        const PLAYER: &str = "media_player";

        /// The base of the artwork URLs of each Remote: they are connected through different
        /// addresses.
        fn base(conn: ConnId) -> &'static str {
            match conn {
                1 => "http://127.0.0.1:9090",
                _ => "http://nas.example:9999",
            }
        }

        /// The messages as the Remotes get them: name, receiver and data.
        fn delivered(effects: &[Effect]) -> Vec<(ConnId, String, Value)> {
            let sent = effects.iter().filter_map(|effect| match effect {
                Effect::Send { conn, message } => {
                    let mut message = message.clone();
                    crate::artwork::complete(&mut message, base(*conn));
                    let msg = message.msg.unwrap_or_default();
                    Some((*conn, msg, message.msg_data.unwrap_or_default()))
                }
                _ => None,
            });
            sent.collect()
        }

        /// The image URL each Remote gets in the `entity_change` events.
        fn images(effects: &[Effect]) -> Vec<(ConnId, Value)> {
            let changes = delivered(effects).into_iter();
            let changes = changes.filter(|(_, msg, _)| msg == "entity_change");
            changes
                .map(|(conn, _, data)| (conn, data["attributes"]["media_image_url"].clone()))
                .collect()
        }

        /// What the store is told about the artwork in use.
        fn tracked(effects: &[Effect]) -> Vec<(Vec<String>, Vec<String>)> {
            let tracked = effects.iter().filter_map(|effect| match effect {
                Effect::Artwork { used, unused } => Some((used.clone(), unused.clone())),
                _ => None,
            });
            tracked.collect()
        }

        fn reference(name: &str) -> Value {
            json!(format!("uc-artwork:{name}/normal"))
        }

        fn url(conn: ConnId, name: &str) -> Value {
            json!(format!("{}/artwork/{name}/normal", base(conn)))
        }

        fn player(id: &str, name: &str) -> Entity<Raw> {
            let image =
                RawUpdate::new().set("media_image_url", format!("uc-artwork:{name}/normal"));
            Raw::entity(PLAYER, id, "Player").with_attributes(image)
        }

        fn strings(names: &[&str]) -> Vec<String> {
            names.iter().map(|name| (*name).to_owned()).collect()
        }

        #[test]
        fn each_remote_gets_urls_with_its_own_address() {
            let mut core = core_with(&[1, 2]);
            core.handle(request(1, 3, "get_entity_states", None));
            subscribe(&mut core, 1, &["mp"]);
            subscribe(&mut core, 2, &["mp"]);

            // Added and updated.
            let effects = add(&mut core, player("mp", "abc"));
            assert_eq!(images(&effects), [(1, url(1, "abc")), (2, url(2, "abc"))]);
            let effects = update(
                &mut core,
                "mp",
                json!({ "media_image_url": reference("def") }),
            );
            assert_eq!(images(&effects), [(1, url(1, "def")), (2, url(2, "def"))]);
            // The same artwork again: nothing is sent.
            let effects = update(
                &mut core,
                "mp",
                json!({ "media_image_url": reference("def") }),
            );
            assert!(effects.is_empty(), "{effects:?}");

            // The states on request.
            let effects = core.handle(request(2, 4, "get_entity_states", None));
            let states = &delivered(&effects)[0].2;
            assert_eq!(states[0]["attributes"]["media_image_url"], url(2, "def"));

            // A new subscription.
            core.handle(request(
                1,
                5,
                "unsubscribe_events",
                Some(json!({ "entity_ids": ["mp"] })),
            ));
            let effects = subscribe(&mut core, 1, &["mp"]);
            assert_eq!(images(&effects), [(1, url(1, "def"))]);

            // The end of standby.
            core.handle(event(2, "enter_standby"));
            let effects = update(
                &mut core,
                "mp",
                json!({ "media_image_url": reference("ghi") }),
            );
            assert_eq!(images(&effects), [(1, url(1, "ghi"))]);
            let effects = core.handle(event(2, "exit_standby"));
            assert_eq!(images(&effects), [(2, url(2, "ghi"))]);

            // A value of the driver stays as it is.
            let own = json!("http://192.0.2.5/cover.jpg?t=1");
            let effects = update(&mut core, "mp", json!({ "media_image_url": own }));
            assert_eq!(images(&effects), [(1, own.clone()), (2, own)]);
        }

        #[test]
        fn thumbnails_of_media_answers_get_the_address_of_their_remote() {
            let mut core = core_with(&[1, 2]);
            let item = json!({ "media_id": "1", "title": "A", "thumbnail": reference("abc") });
            for conn in [1, 2] {
                let answer = json!({ "media": { "media_id": "r", "title": "R", "items": [item] } });
                let effects = core.handle(Input::MediaFinished {
                    conn,
                    req_id: 4,
                    result: Ok(MediaAnswer::Browse(answer)),
                });
                let (_, msg, data) = &delivered(&effects)[0];
                assert_eq!(msg, "media_browse");
                assert_eq!(data["media"]["items"][0]["thumbnail"], url(conn, "abc"));

                let answer = json!({ "media": [item] });
                let effects = core.handle(Input::MediaFinished {
                    conn,
                    req_id: 5,
                    result: Ok(MediaAnswer::Search(answer)),
                });
                let (_, msg, data) = &delivered(&effects)[0];
                assert_eq!(msg, "media_search");
                assert_eq!(data["media"][0]["thumbnail"], url(conn, "abc"));
            }
        }

        #[test]
        fn the_store_is_told_which_artwork_is_in_use() {
            let mut core = core(None);
            let effects = add(&mut core, player("a", "abc"));
            assert_eq!(tracked(&effects), [(strings(&["abc"]), vec![])]);
            // Another entity with the same artwork counts on its own.
            let effects = add(&mut core, player("b", "abc"));
            assert_eq!(tracked(&effects), [(strings(&["abc"]), vec![])]);

            let all_sizes = json!({
                "media_image_url": reference("def"),
                "media_image_url_small": "uc-artwork:def/small",
            });
            let effects = update(&mut core, "a", all_sizes);
            assert_eq!(tracked(&effects), [(strings(&["def"]), strings(&["abc"]))]);
            // Other attributes change nothing.
            assert!(tracked(&update(&mut core, "a", json!({ "media_title": "T" }))).is_empty());

            // Cleared.
            let cleared = json!({ "media_image_url": null, "media_image_url_small": null });
            let effects = update(&mut core, "a", cleared);
            assert_eq!(tracked(&effects), [(vec![], strings(&["def"]))]);

            // Removed, also with its device.
            assert_eq!(
                tracked(&remove(&mut core, "b")),
                [(vec![], strings(&["abc"]))]
            );
            core.add_device("hub".into(), T).unwrap();
            let entity = player("c", "ghi");
            let added = core.add_entity(
                entity.def,
                entity.attributes,
                T,
                Some(("hub".into(), T)),
                false,
            );
            assert_eq!(tracked(&added.unwrap()), [(strings(&["ghi"]), vec![])]);
            let (_, effects) = core.remove_device("hub", T);
            assert_eq!(tracked(&effects), [(vec![], strings(&["ghi"]))]);
        }
    }
}
