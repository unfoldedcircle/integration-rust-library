//! Command lanes: the tasks that execute commands, one at a time per lane.
//!
//! The entities of a device share the lane of the device, which keeps the commands of a device
//! in order. An entity without a device has a lane of its own.

use std::collections::HashMap;
use std::future::Future;
use std::panic::AssertUnwindSafe;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use futures_util::FutureExt;
use serde_json::{Map, Value};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use tracing::{error, warn};

use super::{CommandError, CommandHandler, EntityHandle, EntityKind};
use crate::Error;
use crate::engine::Command;
use crate::engine::core::{ConnId, Input};

/// How many commands may wait in one lane.
pub(crate) const JOB_QUEUE: usize = 32;
/// How many handlers may wait to be registered in one lane. The task that adds an entity waits
/// when the queue is full.
const CONTROL_QUEUE: usize = 8;

/// A command of a Remote for an entity of a lane.
#[derive(Debug)]
pub(crate) struct Job {
    /// The connection and request to answer.
    pub(crate) conn: ConnId,
    pub(crate) req_id: u32,
    pub(crate) entity_id: String,
    pub(crate) cmd_id: String,
    pub(crate) params: Map<String, Value>,
}

type Call = Pin<Box<dyn Future<Output = Result<(), CommandError>> + Send>>;
/// Parses a command id and parameters for the kind of an entity and calls its handler.
type ErasedHandler = Box<dyn Fn(String, Map<String, Value>) -> Call + Send + Sync>;

/// The handler of an entity for a lane.
struct Registration {
    entity_id: String,
    handler: ErasedHandler,
    /// Cancelled by the engine when the entity is removed.
    removed: CancellationToken,
}

/// The way into a lane. The lane ends when all of these and all job queues taken from them
/// are dropped.
#[derive(Clone)]
pub(crate) struct Lane {
    jobs: mpsc::Sender<Job>,
    control: mpsc::Sender<Registration>,
}

impl Lane {
    /// Starts a lane. `engine` receives the results of the commands, `deadline` is how long a
    /// handler may take.
    pub(crate) fn spawn(engine: mpsc::Sender<Command>, deadline: Duration) -> Self {
        let (jobs, jobs_rx) = mpsc::channel(JOB_QUEUE);
        let (control, control_rx) = mpsc::channel(CONTROL_QUEUE);
        tokio::spawn(run(engine, jobs_rx, control_rx, deadline));
        Self { jobs, control }
    }

    /// The queue the engine puts the commands of the lane's entities into.
    pub(crate) fn jobs(&self) -> mpsc::Sender<Job> {
        self.jobs.clone()
    }

    /// Registers the handler of an entity. Returns the token to cancel when the entity is
    /// removed or was not added after all.
    pub(crate) async fn register<K: EntityKind>(
        &self,
        entity: EntityHandle<K>,
        handler: impl CommandHandler<K>,
    ) -> Result<CancellationToken, Error> {
        let removed = CancellationToken::new();
        let registration = Registration {
            entity_id: entity.id().to_owned(),
            handler: erase(entity, handler),
            removed: removed.clone(),
        };
        let sent = self.control.send(registration).await;
        sent.map(|()| removed).map_err(|_| Error::Stopped)
    }
}

fn erase<K: EntityKind>(entity: EntityHandle<K>, handler: impl CommandHandler<K>) -> ErasedHandler {
    let handler = Arc::new(handler);
    Box::new(move |cmd_id, params| {
        let (entity, handler) = (entity.clone(), handler.clone());
        Box::pin(async move {
            let command = K::parse_command(&cmd_id, params)?;
            handler.command(&entity, command).await
        })
    })
}

/// Executes the jobs of a lane until its job queue is closed. Reports the result of every job
/// to the engine.
async fn run(
    engine: mpsc::Sender<Command>,
    mut jobs: mpsc::Receiver<Job>,
    mut control: mpsc::Receiver<Registration>,
    deadline: Duration,
) {
    let mut handlers: HashMap<String, (ErasedHandler, CancellationToken)> = HashMap::new();
    let mut control_open = true;
    loop {
        let job = tokio::select! {
            // Handlers first: an entity is registered here before the engine knows it, so its
            // first command must find the handler.
            biased;
            registration = control.recv(), if control_open => {
                match registration {
                    Some(registration) => {
                        handlers.retain(|_, (_, removed)| !removed.is_cancelled());
                        let entry = (registration.handler, registration.removed);
                        handlers.insert(registration.entity_id, entry);
                    }
                    None => control_open = false,
                }
                continue;
            }
            job = jobs.recv() => match job {
                Some(job) => job,
                None => break,
            },
        };

        let result = match handlers.get(&job.entity_id) {
            Some((handler, removed)) if !removed.is_cancelled() => {
                execute(handler, &job.entity_id, job.cmd_id, job.params, deadline).await
            }
            // The entity was removed while the command waited.
            _ => {
                handlers.remove(&job.entity_id);
                Err(CommandError::NotFound(format!("entity {}", job.entity_id)))
            }
        };
        let finished = Input::CommandFinished {
            conn: job.conn,
            req_id: job.req_id,
            result,
        };
        if engine.send(Command::Input(finished)).await.is_err() {
            break;
        }
    }
}

async fn execute(
    handler: &ErasedHandler,
    entity_id: &str,
    cmd_id: String,
    params: Map<String, Value>,
    deadline: Duration,
) -> Result<(), CommandError> {
    // The handler is driver code: neither a panic nor a hang may stop the lane. Unwind safety:
    // after a panic the handler is only called again, with a new command.
    let name = cmd_id.clone();
    let call = AssertUnwindSafe(async { handler(cmd_id, params).await }).catch_unwind();
    match tokio::time::timeout(deadline, call).await {
        Ok(Ok(result)) => result,
        Ok(Err(_)) => {
            error!(
                entity = entity_id,
                cmd_id = name,
                "the command handler panicked"
            );
            Err(CommandError::Failed("the command handler panicked".into()))
        }
        Err(_) => {
            warn!(
                entity = entity_id,
                cmd_id = name,
                "the command handler did not finish in time"
            );
            Err(CommandError::Timeout)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::entity::{Switch, SwitchCommand};

    const DEADLINE: Duration = Duration::from_millis(100);

    /// A lane with the switches `a` and `b`, whose handler does what the test says per command.
    struct Fixture {
        lane: Lane,
        jobs: mpsc::Sender<Job>,
        engine: mpsc::Receiver<Command>,
        engine_tx: mpsc::Sender<Command>,
        handled: Arc<Mutex<Vec<String>>>,
        removed: HashMap<&'static str, CancellationToken>,
        next_req_id: u32,
    }

    impl Fixture {
        async fn start() -> Self {
            let (engine_tx, engine) = mpsc::channel(64);
            let lane = Lane::spawn(engine_tx.clone(), DEADLINE);
            let mut fixture = Self {
                jobs: lane.jobs(),
                lane,
                engine,
                engine_tx,
                handled: Arc::default(),
                removed: HashMap::new(),
                next_req_id: 0,
            };
            fixture.register("a").await;
            fixture.register("b").await;
            fixture
        }

        async fn register(&mut self, id: &'static str) {
            let log = self.handled.clone();
            let handler = move |entity: EntityHandle<Switch>, command: SwitchCommand| {
                let log = log.clone();
                async move {
                    match command {
                        // "on" succeeds after a moment, so that order can be observed.
                        SwitchCommand::On => tokio::time::sleep(Duration::from_millis(10)).await,
                        SwitchCommand::Off => {
                            return Err(CommandError::ServiceUnavailable("offline".into()));
                        }
                        SwitchCommand::Toggle => std::future::pending().await,
                    }
                    log.lock().unwrap().push(entity.id().to_owned());
                    Ok(())
                }
            };
            let entity = EntityHandle::<Switch>::new(id, self.engine_tx.clone());
            let removed = self.lane.register(entity, handler).await.unwrap();
            self.removed.insert(id, removed);
        }

        async fn send(&mut self, entity_id: &str, cmd_id: &str) -> u32 {
            self.next_req_id += 1;
            let job = Job {
                conn: 7,
                req_id: self.next_req_id,
                entity_id: entity_id.to_owned(),
                cmd_id: cmd_id.to_owned(),
                params: Map::new(),
            };
            self.jobs.send(job).await.unwrap();
            self.next_req_id
        }

        async fn result(&mut self) -> (u32, Result<(), CommandError>) {
            match self.engine.recv().await {
                Some(Command::Input(Input::CommandFinished {
                    conn: 7,
                    req_id,
                    result,
                })) => (req_id, result),
                _ => panic!("the lane reports a finished command"),
            }
        }
    }

    fn not_found(entity_id: &str) -> Result<(), CommandError> {
        Err(CommandError::NotFound(format!("entity {entity_id}")))
    }

    #[tokio::test]
    async fn commands_of_a_lane_run_in_order_across_entities() {
        let mut lane = Fixture::start().await;
        let first = lane.send("a", "on").await;
        let second = lane.send("b", "on").await;
        let third = lane.send("a", "on").await;

        for req_id in [first, second, third] {
            assert_eq!(lane.result().await, (req_id, Ok(())));
        }
        assert_eq!(*lane.handled.lock().unwrap(), ["a", "b", "a"]);
    }

    #[tokio::test]
    async fn errors_are_reported() {
        let mut lane = Fixture::start().await;
        let off = lane.send("a", "off").await;
        let unknown_command = lane.send("a", "fly").await;
        let unknown_entity = lane.send("c", "on").await;

        assert_eq!(
            lane.result().await,
            (off, Err(CommandError::ServiceUnavailable("offline".into())))
        );
        assert_eq!(
            lane.result().await,
            (
                unknown_command,
                Err(CommandError::NotImplemented("unknown command: fly".into()))
            )
        );
        assert_eq!(lane.result().await, (unknown_entity, not_found("c")));
    }

    #[tokio::test]
    async fn a_hanging_handler_times_out_and_the_next_command_runs() {
        let mut lane = Fixture::start().await;
        let toggle = lane.send("a", "toggle").await;
        let on = lane.send("b", "on").await;

        assert_eq!(lane.result().await, (toggle, Err(CommandError::Timeout)));
        assert_eq!(lane.result().await, (on, Ok(())));
    }

    #[tokio::test]
    async fn a_panicking_handler_fails_and_the_next_command_runs() {
        let mut lane = Fixture::start().await;
        let handler = |_: EntityHandle<Switch>, command: SwitchCommand| async move {
            assert!(command != SwitchCommand::Off, "off is not possible");
            Ok(())
        };
        let entity = EntityHandle::<Switch>::new("fragile", lane.engine_tx.clone());
        lane.lane.register(entity, handler).await.unwrap();

        let off = lane.send("fragile", "off").await;
        let on = lane.send("fragile", "on").await;
        assert_eq!(
            lane.result().await,
            (
                off,
                Err(CommandError::Failed("the command handler panicked".into()))
            )
        );
        assert_eq!(lane.result().await, (on, Ok(())));
    }

    #[tokio::test]
    async fn waiting_commands_of_a_removed_entity_are_not_found() {
        let mut lane = Fixture::start().await;
        let running = lane.send("a", "on").await;
        let waiting = lane.send("a", "on").await;
        let other = lane.send("b", "on").await;
        // The engine cancels the token when the entity is removed.
        lane.removed["a"].cancel();

        // The first command may have started before the removal.
        assert_eq!(lane.result().await.0, running);
        assert_eq!(lane.result().await, (waiting, not_found("a")));
        assert_eq!(lane.result().await, (other, Ok(())));
    }

    #[tokio::test]
    async fn the_lane_ends_when_nothing_can_reach_it() {
        let Fixture {
            lane,
            jobs,
            mut engine,
            engine_tx,
            handled,
            ..
        } = Fixture::start().await;
        // The handlers of the lane keep engine senders; the test's own must go.
        drop((engine_tx, handled));

        // Without the lane handle the job queue still works: an entity without a device.
        drop(lane);
        let job = Job {
            conn: 7,
            req_id: 1,
            entity_id: "a".to_owned(),
            cmd_id: "on".to_owned(),
            params: Map::new(),
        };
        jobs.send(job).await.unwrap();
        assert!(engine.recv().await.is_some());

        // The lane task ends and drops the handlers with their engine senders.
        drop(jobs);
        assert!(engine.recv().await.is_none());
    }
}
