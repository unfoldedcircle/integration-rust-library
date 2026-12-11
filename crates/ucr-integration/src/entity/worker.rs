//! The task that executes the commands of one entity, one after the other.

use std::panic::AssertUnwindSafe;
use std::time::Duration;

use futures_util::FutureExt;
use serde_json::{Map, Value};
use tokio::sync::mpsc;
use tracing::{error, warn};

use super::{CommandError, CommandHandler, EntityHandle, EntityKind};
use crate::engine::Command;
use crate::engine::core::{ConnId, Input};

/// How many commands may wait for one entity.
pub(crate) const JOB_QUEUE: usize = 32;

/// A command of a Remote for the entity of a worker.
#[derive(Debug)]
pub(crate) struct Job {
    /// The connection and request to answer.
    pub(crate) conn: ConnId,
    pub(crate) req_id: u32,
    pub(crate) cmd_id: String,
    pub(crate) params: Map<String, Value>,
}

/// Executes the jobs of an entity until the engine closes the queue, which it does when the
/// entity is removed or the driver stops. Reports the result of every job to the engine.
pub(crate) async fn run<K: EntityKind>(
    entity: EntityHandle<K>,
    handler: impl CommandHandler<K>,
    mut jobs: mpsc::Receiver<Job>,
    deadline: Duration,
) {
    while let Some(job) = jobs.recv().await {
        let result = if jobs.is_closed() {
            // Jobs that were waiting when the entity was removed.
            Err(CommandError::NotFound(format!("entity {}", entity.id())))
        } else {
            execute(&entity, &handler, &job.cmd_id, job.params, deadline).await
        };
        let finished = Input::CommandFinished {
            conn: job.conn,
            req_id: job.req_id,
            result,
        };
        if entity
            .commands()
            .send(Command::Input(finished))
            .await
            .is_err()
        {
            break;
        }
    }
}

async fn execute<K: EntityKind>(
    entity: &EntityHandle<K>,
    handler: &impl CommandHandler<K>,
    cmd_id: &str,
    params: Map<String, Value>,
    deadline: Duration,
) -> Result<(), CommandError> {
    let command = K::parse_command(cmd_id, params)?;
    // The handler is driver code: neither a panic nor a hang may stop the worker. Unwind
    // safety: after a panic the handler is only called again, with a new command.
    let call = AssertUnwindSafe(async { handler.command(entity, command).await }).catch_unwind();
    match tokio::time::timeout(deadline, call).await {
        Ok(Ok(result)) => result,
        Ok(Err(_)) => {
            error!(entity = entity.id(), cmd_id, "the command handler panicked");
            Err(CommandError::Failed("the command handler panicked".into()))
        }
        Err(_) => {
            warn!(
                entity = entity.id(),
                cmd_id, "the command handler did not finish in time"
            );
            Err(CommandError::Timeout)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::entity::{Switch, SwitchCommand};

    const DEADLINE: Duration = Duration::from_millis(100);

    /// A worker for a switch whose handler does what the test says per command.
    struct Fixture {
        jobs: mpsc::Sender<Job>,
        engine: mpsc::Receiver<Command>,
        handled: Arc<Mutex<Vec<SwitchCommand>>>,
        next_req_id: u32,
    }

    impl Fixture {
        fn start() -> Self {
            let (commands, engine) = mpsc::channel(8);
            let (jobs, jobs_rx) = mpsc::channel(JOB_QUEUE);
            let handled = Arc::new(Mutex::new(Vec::new()));
            let log = handled.clone();
            let handler = move |_: EntityHandle<Switch>, command: SwitchCommand| {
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
                    log.lock().unwrap().push(command);
                    Ok(())
                }
            };
            let entity = EntityHandle::<Switch>::new("switch-1", commands);
            tokio::spawn(run(entity, handler, jobs_rx, DEADLINE));
            Self {
                jobs,
                engine,
                handled,
                next_req_id: 0,
            }
        }

        async fn send(&mut self, cmd_id: &str) -> u32 {
            self.next_req_id += 1;
            let job = Job {
                conn: 7,
                req_id: self.next_req_id,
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
                _ => panic!("the worker reports a finished command"),
            }
        }
    }

    #[tokio::test]
    async fn results_are_reported_in_order() {
        let mut worker = Fixture::start();
        let on = worker.send("on").await;
        let off = worker.send("off").await;
        let unknown = worker.send("fly").await;

        assert_eq!(worker.result().await, (on, Ok(())));
        assert_eq!(
            worker.result().await,
            (off, Err(CommandError::ServiceUnavailable("offline".into())))
        );
        assert_eq!(
            worker.result().await,
            (
                unknown,
                Err(CommandError::NotImplemented("unknown command: fly".into()))
            )
        );
        assert_eq!(*worker.handled.lock().unwrap(), [SwitchCommand::On]);
    }

    #[tokio::test]
    async fn a_hanging_handler_times_out_and_the_next_command_runs() {
        let mut worker = Fixture::start();
        let toggle = worker.send("toggle").await;
        let on = worker.send("on").await;

        assert_eq!(worker.result().await, (toggle, Err(CommandError::Timeout)));
        assert_eq!(worker.result().await, (on, Ok(())));
    }

    #[tokio::test]
    async fn a_panicking_handler_fails_and_the_next_command_runs() {
        let (commands, mut engine) = mpsc::channel(8);
        let (jobs, jobs_rx) = mpsc::channel(JOB_QUEUE);
        let handler = |_: EntityHandle<Switch>, command: SwitchCommand| async move {
            assert!(command != SwitchCommand::Off, "off is not possible");
            Ok(())
        };
        let entity = EntityHandle::<Switch>::new("switch-1", commands);
        tokio::spawn(run(entity, handler, jobs_rx, DEADLINE));

        for (req_id, cmd_id) in [(1, "off"), (2, "on")] {
            let job = Job {
                conn: 1,
                req_id,
                cmd_id: cmd_id.to_owned(),
                params: Map::new(),
            };
            jobs.send(job).await.unwrap();
        }

        let mut results = Vec::new();
        for _ in 0..2 {
            if let Some(Command::Input(Input::CommandFinished { result, .. })) = engine.recv().await
            {
                results.push(result);
            }
        }
        assert_eq!(
            results,
            [
                Err(CommandError::Failed("the command handler panicked".into())),
                Ok(())
            ]
        );
    }

    #[tokio::test]
    async fn waiting_commands_of_a_removed_entity_are_not_found() {
        let mut worker = Fixture::start();
        let running = worker.send("on").await;
        let waiting = worker.send("on").await;
        // The engine drops its side of the queue when the entity is removed.
        let (closed, _) = mpsc::channel(1);
        drop(std::mem::replace(&mut worker.jobs, closed));

        assert_eq!(worker.result().await.0, running);
        assert_eq!(
            worker.result().await,
            (
                waiting,
                Err(CommandError::NotFound("entity switch-1".into()))
            )
        );
    }
}
