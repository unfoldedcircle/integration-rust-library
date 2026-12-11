//! The engine: the one task that owns the state of the driver.
//!
//! Connections and handles send it [`Command`]s through a bounded queue. It feeds them to the
//! [`Core`], which has no I/O, and applies the effects. It never waits for a Remote or for
//! driver code.

pub(crate) mod core;

use std::collections::{HashMap, VecDeque};
use std::time::Duration;

use serde_json::{Map, Value};
use tokio::sync::mpsc::error::TrySendError;
use tokio::sync::{mpsc, oneshot};
use tokio_util::sync::CancellationToken;
use tracing::warn;

use self::core::{ConnId, Core, Dispatch, Effect, Input};
use crate::Error;
use crate::entity::CommandError;
use crate::entity::worker::Job;
use crate::protocol::entity::EntityDef;
use crate::protocol::outgoing;

/// How many commands may wait for the engine. Senders wait when the queue is full.
pub(crate) const COMMAND_QUEUE: usize = 256;
/// How many messages may wait to be written to one Remote.
pub(crate) const OUTBOUND_QUEUE: usize = 256;
/// How long a Remote has to authenticate by message.
const AUTH_TIMEOUT: Duration = Duration::from_secs(10);

/// What the engine is asked to do. A `reply` receives the outcome.
pub(crate) enum Command {
    /// A Remote connected.
    Open {
        conn: ConnId,
        header_auth: bool,
        link: Link,
    },
    /// The driver adds an entity. `jobs` is the queue of the worker that executes its commands.
    AddEntity {
        def: EntityDef,
        attributes: Map<String, Value>,
        jobs: mpsc::Sender<Job>,
        reply: oneshot::Sender<Result<(), Error>>,
    },
    /// The driver replaces the definition of an entity.
    RedefineEntity {
        def: EntityDef,
        reply: oneshot::Sender<Result<(), Error>>,
    },
    /// The driver removes an entity.
    RemoveEntity {
        id: String,
        reply: oneshot::Sender<Result<(), Error>>,
    },
    Input(Input),
}

/// What a connection task is asked to do.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Outbound {
    /// Send a text message.
    Message(String),
    /// Close the connection with a WebSocket close code.
    Close(u16),
}

/// The engine's side of a connection.
pub(crate) struct Link {
    pub(crate) outbound: mpsc::Sender<Outbound>,
    /// Ends the connection task at once.
    pub(crate) cancel: CancellationToken,
}

/// The connections the engine can send to.
#[derive(Default)]
struct Links(HashMap<ConnId, Link>);

impl Links {
    /// Queues something for a connection. A Remote that does not read what is sent to it is
    /// disconnected instead of waited for.
    fn send(&mut self, conn: ConnId, outbound: Outbound) {
        let Some(link) = self.0.get(&conn) else {
            return;
        };
        if link.outbound.try_send(outbound).is_err() {
            warn!(conn, "closing: the Remote does not read its messages");
            link.cancel.cancel();
            self.0.remove(&conn);
        }
    }
}

/// The job queues of the workers that execute the commands of the entities, by entity id.
#[derive(Default)]
struct Workers(HashMap<String, mpsc::Sender<Job>>);

impl Workers {
    /// Hands a command to the worker of its entity. Returns the error to answer the command
    /// with if the worker cannot take it.
    fn dispatch(&self, dispatch: Dispatch) -> Result<(), (ConnId, u32, CommandError)> {
        let (conn, req_id) = (dispatch.conn, dispatch.req_id);
        let not_found = || CommandError::NotFound(format!("entity {}", dispatch.entity_id));
        let Some(jobs) = self.0.get(&dispatch.entity_id) else {
            return Err((conn, req_id, not_found()));
        };
        let error = match jobs.try_send(Job {
            conn,
            req_id,
            cmd_id: dispatch.cmd_id.clone(),
            params: dispatch.params.clone(),
        }) {
            Ok(()) => return Ok(()),
            Err(TrySendError::Full(_)) => {
                warn!(entity = dispatch.entity_id, "too many commands are waiting");
                CommandError::ServiceUnavailable("too many commands are waiting".into())
            }
            Err(TrySendError::Closed(_)) => not_found(),
        };
        Err((conn, req_id, error))
    }
}

/// Runs the engine until `shutdown` is cancelled.
///
/// `sender` is the engine's own queue, for the timers it starts.
pub(crate) async fn run(
    mut core: Core,
    mut commands: mpsc::Receiver<Command>,
    sender: mpsc::WeakSender<Command>,
    shutdown: CancellationToken,
) {
    let mut links = Links::default();
    let mut workers = Workers::default();
    loop {
        let command = tokio::select! {
            () = shutdown.cancelled() => break,
            command = commands.recv() => match command {
                Some(command) => command,
                None => break,
            },
        };
        // A failed reply means the caller does not wait for it anymore.
        let effects = match command {
            Command::Open {
                conn,
                header_auth,
                link,
            } => {
                links.0.insert(conn, link);
                core.handle(Input::Connected { conn, header_auth })
            }
            Command::AddEntity {
                def,
                attributes,
                jobs,
                reply,
            } => {
                let id = def.entity_id.clone();
                let (result, effects) = split(core.add_entity(def, attributes));
                if result.is_ok() {
                    workers.0.insert(id, jobs);
                }
                let _ = reply.send(result);
                effects
            }
            Command::RedefineEntity { def, reply } => {
                let (result, effects) = split(core.redefine_entity(def));
                let _ = reply.send(result);
                effects
            }
            Command::RemoveEntity { id, reply } => {
                // Closes the queue of the worker, which ends it.
                workers.0.remove(&id);
                let effects = core.handle(Input::RemoveEntity { id });
                let _ = reply.send(Ok(()));
                effects
            }
            Command::Input(input) => {
                if let Input::Disconnected { conn } = input {
                    links.0.remove(&conn);
                }
                core.handle(input)
            }
        };

        let mut effects = VecDeque::from(effects);
        while let Some(effect) = effects.pop_front() {
            match effect {
                Effect::Send { conn, message } => {
                    links.send(conn, Outbound::Message(outgoing::to_text(&message)));
                }
                Effect::Close { conn, code } => links.send(conn, Outbound::Close(code)),
                Effect::StartAuthTimer { conn } => {
                    let sender = sender.clone();
                    tokio::spawn(async move {
                        tokio::time::sleep(AUTH_TIMEOUT).await;
                        if let Some(sender) = sender.upgrade() {
                            let timeout = Command::Input(Input::AuthTimeout { conn });
                            // An error means the engine has stopped.
                            let _ = sender.send(timeout).await;
                        }
                    });
                }
                Effect::Dispatch(dispatch) => {
                    if let Err((conn, req_id, error)) = workers.dispatch(dispatch) {
                        let result = Err(error);
                        effects.extend(core.handle(Input::CommandFinished {
                            conn,
                            req_id,
                            result,
                        }));
                    }
                }
            }
        }
    }
}

/// The outcome for the caller and the effects of a change of the registry.
fn split(result: Result<Vec<Effect>, Error>) -> (Result<(), Error>, Vec<Effect>) {
    match result {
        Ok(effects) => (Ok(()), effects),
        Err(error) => (Err(error), Vec::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(capacity: usize) -> (Link, mpsc::Receiver<Outbound>, CancellationToken) {
        let (outbound, receiver) = mpsc::channel(capacity);
        let cancel = CancellationToken::new();
        let link = Link {
            outbound,
            cancel: cancel.clone(),
        };
        (link, receiver, cancel)
    }

    #[test]
    fn a_full_queue_closes_only_that_connection() {
        let (stalled, _stalled_rx, stalled_cancel) = link(1);
        let (healthy, mut healthy_rx, healthy_cancel) = link(2);
        let mut links = Links::default();
        links.0.insert(1, stalled);
        links.0.insert(2, healthy);

        for n in 0..2 {
            links.send(1, Outbound::Message(n.to_string()));
            links.send(2, Outbound::Message(n.to_string()));
        }

        assert!(stalled_cancel.is_cancelled());
        assert!(!links.0.contains_key(&1));
        assert!(!healthy_cancel.is_cancelled());
        assert_eq!(healthy_rx.try_recv(), Ok(Outbound::Message("0".into())));
        assert_eq!(healthy_rx.try_recv(), Ok(Outbound::Message("1".into())));

        // Nothing happens for a connection that is gone.
        links.send(1, Outbound::Close(1008));
    }

    #[test]
    fn a_connection_that_ended_is_dropped() {
        let (ended, ended_rx, ended_cancel) = link(1);
        drop(ended_rx);
        let mut links = Links::default();
        links.0.insert(1, ended);

        links.send(1, Outbound::Message("x".into()));
        assert!(ended_cancel.is_cancelled());
        assert!(links.0.is_empty());
    }

    fn dispatch(entity_id: &str, req_id: u32) -> Dispatch {
        Dispatch {
            conn: 3,
            req_id,
            entity_id: entity_id.to_owned(),
            cmd_id: "on".to_owned(),
            params: Map::new(),
        }
    }

    #[test]
    fn a_command_goes_to_the_worker_of_its_entity() {
        let (jobs, mut jobs_rx) = mpsc::channel(1);
        let mut workers = Workers::default();
        workers.0.insert("switch-1".to_owned(), jobs);

        assert!(workers.dispatch(dispatch("switch-1", 5)).is_ok());
        let job = jobs_rx.try_recv().unwrap();
        assert_eq!((job.conn, job.req_id, job.cmd_id.as_str()), (3, 5, "on"));
    }

    #[test]
    fn a_command_that_cannot_wait_is_answered_with_an_error() {
        let (jobs, jobs_rx) = mpsc::channel(1);
        let mut workers = Workers::default();
        workers.0.insert("switch-1".to_owned(), jobs);

        assert!(workers.dispatch(dispatch("switch-1", 1)).is_ok());
        assert_eq!(
            workers.dispatch(dispatch("switch-1", 2)),
            Err((
                3,
                2,
                CommandError::ServiceUnavailable("too many commands are waiting".into())
            ))
        );
        // The worker ended, or there never was one.
        drop(jobs_rx);
        let not_found = |id: &str| CommandError::NotFound(format!("entity {id}"));
        assert_eq!(
            workers.dispatch(dispatch("switch-1", 3)),
            Err((3, 3, not_found("switch-1")))
        );
        assert_eq!(
            workers.dispatch(dispatch("other", 4)),
            Err((3, 4, not_found("other")))
        );
    }
}
