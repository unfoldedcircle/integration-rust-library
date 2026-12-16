//! The IR emitter entity.

use std::str::FromStr;

use serde_json::{Map, Value, json};
use uc_api::intg::{IntgIrEmitterCommand, IntgIrEmitterFeature, IntgIrEmitterOptionField};

use super::params::Params;
use super::{CommandError, Entity, EntityKind, STATE, UNAVAILABLE, UNKNOWN, rules, sealed};
use crate::Text;

/// The format of an IR code if a command names none.
const DEFAULT_FORMAT: &str = "PRONTO";
/// The largest repeat count; a larger one runs with it.
const MAX_REPEAT: i64 = 100;

/// A device that sends infrared codes, which the Remote uses to control IR devices out of its
/// own reach.
///
/// ```
/// use ucr_integration::entity::{IrEmitter, IrEmitterState};
///
/// let blaster = IrEmitter::entity("ir.rack", "Rack blaster")
///     .with_ports([("1", "Front"), ("2", "Rear")])
///     .with_formats(["HEX"])
///     .with_attributes(IrEmitterState::On);
/// ```
#[derive(Debug, Clone, Copy)]
pub struct IrEmitter;

impl IrEmitter {
    /// Defines an IR emitter entity.
    ///
    /// `id` identifies the entity in the driver and must not change, because the Remote stores
    /// it for every entity the user configured.
    pub fn entity(id: impl Into<String>, name: impl Into<Text>) -> Entity<IrEmitter> {
        let mut entity = Entity::new(uc_api::EntityType::IrEmitter.as_ref(), id, name);
        entity.def.features = vec![IntgIrEmitterFeature::SendIr.as_ref().to_owned()];
        entity
    }
}

impl Entity<IrEmitter> {
    /// Sets the outputs of the emitter, each with an id of 1 to 32 characters and a name for the
    /// user of 1 to 50 characters. An emitter with one output needs none.
    #[must_use]
    pub fn with_ports<I: Into<String>, N: Into<String>>(
        mut self,
        ports: impl IntoIterator<Item = (I, N)>,
    ) -> Self {
        let port = |(id, name): (I, N)| json!({ "id": id.into(), "name": name.into() });
        let ports: Vec<Value> = ports.into_iter().map(port).collect();
        let option = IntgIrEmitterOptionField::Ports.as_ref();
        self.def.options.insert(option.to_owned(), ports.into());
        self
    }

    /// Sets the IR code formats the emitter takes besides `PRONTO`, which every emitter takes,
    /// for example `HEX` for codes learned with a dock.
    #[must_use]
    pub fn with_formats<S: Into<String>>(mut self, formats: impl IntoIterator<Item = S>) -> Self {
        let formats: Vec<String> = formats.into_iter().map(Into::into).collect();
        let option = IntgIrEmitterOptionField::IrFormats.as_ref();
        self.def.options.insert(option.to_owned(), formats.into());
        self
    }
}

/// The state of an IR emitter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum IrEmitterState {
    /// The emitter is ready to send.
    On,
    /// The emitter cannot be reached. The Remote shows it as inactive.
    Unavailable,
    /// The emitter can be reached, but its state is not known.
    Unknown,
}

/// A change of the attributes of an IR emitter. It has one attribute, its state, so an
/// [`IrEmitterState`] can be used wherever an update is expected.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IrEmitterUpdate {
    state: Option<IrEmitterState>,
}

impl IrEmitterUpdate {
    /// An update that changes nothing yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the state.
    #[must_use]
    pub fn state(mut self, state: IrEmitterState) -> Self {
        self.state = Some(state);
        self
    }
}

impl From<IrEmitterState> for IrEmitterUpdate {
    fn from(state: IrEmitterState) -> Self {
        Self::new().state(state)
    }
}

/// A command for an IR emitter.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum IrEmitterCommand {
    /// Send an IR code.
    ///
    /// A long press sends this command again and again while the button is held, then
    /// [`Stop`](Self::Stop). While a code is being sent, the same code prolongs it; another
    /// code is answered with [`CommandError::Conflict`](super::CommandError::Conflict) (409).
    /// For that, the handler must not wait until the code is sent: it starts the
    /// transmission, keeps it in its own task, and returns.
    #[non_exhaustive]
    Send {
        /// The code.
        code: String,
        /// The format of the code: `PRONTO`, or one of the formats of the entity.
        format: String,
        /// The id of the output to send on; `None` for the only or the default output.
        port: Option<String>,
        /// How many times to send the code; 1 for once.
        repeat: u32,
    },
    /// Stop what is being sent.
    #[non_exhaustive]
    Stop {
        /// The id of the output; `None` for the only or the default output.
        port: Option<String>,
    },
}

impl IrEmitterCommand {
    /// The command id of the Integration API, as a Remote sends it, such as `send_ir`: for log
    /// lines and error texts, also of a command the driver does not support. The name stays
    /// valid after the command is taken apart.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Send { .. } => IntgIrEmitterCommand::SendIr.as_ref(),
            Self::Stop { .. } => IntgIrEmitterCommand::StopIr.as_ref(),
        }
    }
}

impl sealed::Sealed for IrEmitter {}

impl EntityKind for IrEmitter {
    type Command = IrEmitterCommand;
    type Update = IrEmitterUpdate;

    fn validate(_features: &[String], options: &Map<String, Value>) -> Result<(), String> {
        let ports = IntgIrEmitterOptionField::Ports.as_ref();
        rules::lengths_in_list(options, ports, "id", 1..=32)?;
        rules::lengths_in_list(options, ports, "name", 1..=50)
    }

    fn parse_command(
        cmd_id: &str,
        params: Map<String, Value>,
    ) -> Result<Self::Command, CommandError> {
        let params = Params::new(params);
        let port = || params.text("port").map(|port| port.map(str::to_owned));
        match IntgIrEmitterCommand::from_str(cmd_id) {
            Ok(IntgIrEmitterCommand::SendIr) => Ok(IrEmitterCommand::Send {
                code: params.required_text("code")?.to_owned(),
                format: params.text("format")?.unwrap_or(DEFAULT_FORMAT).to_owned(),
                port: port()?,
                // As for a remote entity: 0 is what a Remote's editor allows besides 1 for
                // "once", and a value over the limit runs with the limit.
                repeat: {
                    let repeat = params.at_most("repeat", MAX_REPEAT)?.unwrap_or(1).max(1);
                    u32::try_from(repeat).unwrap_or(1)
                },
            }),
            Ok(IntgIrEmitterCommand::StopIr) => Ok(IrEmitterCommand::Stop { port: port()? }),
            Err(_) => Err(CommandError::unknown_command(cmd_id)),
        }
    }

    fn attributes(update: Self::Update) -> Map<String, Value> {
        let mut attributes = Map::new();
        if let Some(state) = update.state {
            let state = match state {
                IrEmitterState::On => "ON",
                IrEmitterState::Unavailable => UNAVAILABLE,
                IrEmitterState::Unknown => UNKNOWN,
            };
            attributes.insert(STATE.to_owned(), state.into());
        }
        attributes
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entity::params::tests::map;

    #[test]
    fn port_ids_and_names_are_checked() {
        let checked = |ports: Vec<(String, String)>| {
            let entity = IrEmitter::entity("ir-1", "Emitter").with_ports(ports);
            IrEmitter::validate(&entity.def.features, &entity.def.options)
        };
        let port = |id: &str, name: &str| vec![(id.to_owned(), name.to_owned())];
        assert_eq!(checked(port(&"i".repeat(32), &"n".repeat(50))), Ok(()));
        for (id, name, problem) in [
            ("", "Front", "the id `` must have 1 to 32 characters"),
            (&*"i".repeat(33), "Front", "the id"),
            ("1", "", "the name `` must have 1 to 50 characters"),
            ("1", &*"n".repeat(51), "the name"),
        ] {
            let error = checked(port(id, name)).unwrap_err();
            assert!(error.contains(problem), "{error}");
        }
    }

    #[test]
    fn definition() {
        let entity = IrEmitter::entity("ir-1", "Emitter");
        assert_eq!(
            serde_json::to_value(&entity.def).unwrap(),
            json!({
                "entity_id": "ir-1",
                "entity_type": "ir_emitter",
                "name": { "en": "Emitter" },
                "features": ["send_ir"]
            })
        );
        let entity = IrEmitter::entity("ir-1", "Emitter")
            .with_ports([("1", "Front"), ("2", "Rear")])
            .with_formats(["HEX"]);
        assert_eq!(
            serde_json::to_value(&entity.def).unwrap()["options"],
            json!({
                "ports": [{ "id": "1", "name": "Front" }, { "id": "2", "name": "Rear" }],
                "ir_formats": ["HEX"]
            })
        );
    }

    #[test]
    fn updates() {
        let attributes = |update: IrEmitterUpdate| Value::Object(IrEmitter::attributes(update));
        assert_eq!(attributes(IrEmitterUpdate::new()), json!({}));
        assert_eq!(
            attributes(IrEmitterState::On.into()),
            json!({ "state": "ON" })
        );
        assert_eq!(
            attributes(IrEmitterState::Unavailable.into()),
            json!({ "state": "UNAVAILABLE" })
        );
        assert_eq!(
            attributes(IrEmitterState::Unknown.into()),
            json!({ "state": "UNKNOWN" })
        );
    }

    #[test]
    fn commands() {
        let parse = |cmd_id, params: Value| IrEmitter::parse_command(cmd_id, map(params));
        assert_eq!(
            parse("send_ir", json!({ "code": "0000 006C", "port": "2" })),
            Ok(IrEmitterCommand::Send {
                code: "0000 006C".into(),
                format: "PRONTO".into(),
                port: Some("2".into()),
                repeat: 1
            })
        );
        assert_eq!(
            parse(
                "send_ir",
                json!({ "code": "3;0x20DF10EF;32;0", "format": "HEX", "repeat": 2 })
            ),
            Ok(IrEmitterCommand::Send {
                code: "3;0x20DF10EF;32;0".into(),
                format: "HEX".into(),
                port: None,
                repeat: 2
            })
        );
        // 0 means once, and a value over the limit runs with the limit, as for a remote.
        let repeat =
            |repeat: Value| match parse("send_ir", json!({ "code": "x", "repeat": repeat })) {
                Ok(IrEmitterCommand::Send { repeat, .. }) => repeat,
                other => panic!("{other:?}"),
            };
        assert_eq!(repeat(json!(0)), 1);
        assert_eq!(repeat(json!(100)), 100);
        assert_eq!(repeat(json!(101)), 100);
        assert_eq!(repeat(json!(1e20)), 100);
        assert_eq!(
            parse("stop_ir", json!({})),
            Ok(IrEmitterCommand::Stop { port: None })
        );
        assert_eq!(
            parse("stop_ir", json!({ "port": "1" })),
            Ok(IrEmitterCommand::Stop {
                port: Some("1".into())
            })
        );
        for (params, error) in [
            (json!({}), "missing parameter: code"),
            (json!({ "code": 5 }), "invalid parameter: code"),
            (
                json!({ "code": "x", "repeat": -1 }),
                "invalid parameter: repeat",
            ),
            (
                json!({ "code": "x", "repeat": 1.5 }),
                "invalid parameter: repeat",
            ),
            (json!({ "code": "x", "port": 2 }), "invalid parameter: port"),
        ] {
            assert_eq!(
                parse("send_ir", params),
                Err(CommandError::BadRequest(error.into()))
            );
        }
        assert!(matches!(
            parse("start_learn", json!({})),
            Err(CommandError::NotImplemented(_))
        ));
    }
}
