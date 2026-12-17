//! Command lanes: the tasks that execute commands, one at a time per lane.
//!
//! The entities of a device share the lane of the device, which keeps the commands of a device
//! in order. An entity without a device has a lane of its own.

use std::collections::HashMap;
use std::future::Future;
use std::panic::AssertUnwindSafe;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use futures_util::stream::FuturesUnordered;
use futures_util::{FutureExt, StreamExt};
use serde_json::{Map, Value};
use tokio::sync::mpsc;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;
use tracing::{debug, error, warn};
use uc_api::intg::IntgRemoteCommand;

use super::{CommandError, CommandHandler, EntityHandle, EntityKind, ReleaseReason};
use crate::Error;
use crate::engine::Command;
use crate::engine::core::{ConnId, Input};

/// How many commands may wait in one lane.
pub(crate) const JOB_QUEUE: usize = 32;
/// How many handlers may wait to be registered in one lane. The task that adds an entity waits
/// when the queue is full; the lane takes registrations also while a handler runs.
const CONTROL_QUEUE: usize = 8;

/// The number of the next registration, unique in the process.
static NEXT_KEY: AtomicU64 = AtomicU64::new(1);

/// A command of a Remote for an entity of a lane.
#[derive(Debug)]
pub(crate) struct Job {
    /// The connection and request to answer.
    pub(crate) conn: ConnId,
    pub(crate) req_id: u32,
    /// The registration of the entity the command was dispatched for.
    pub(crate) key: u64,
    pub(crate) entity_id: String,
    pub(crate) cmd_id: String,
    pub(crate) params: Map<String, Value>,
    /// When the command arrived: its time to be answered counts from here.
    pub(crate) arrived: Instant,
    /// The start of a hold: the handler gets a `Hold` of this command instead of the command
    /// of `cmd_id`, and the lane gives it the `Release` when the ticket ends.
    pub(crate) hold: Option<HeldJob>,
}

/// The start of a hold, in a [`Job`].
#[derive(Debug)]
pub(crate) struct HeldJob {
    /// The name of the held command.
    pub(crate) command: String,
    pub(crate) ticket: HoldTicket,
}

/// How a hold ends: the engine ends the ticket with the reason, the lane gives the handler the
/// release and settles it. Cheap to clone.
#[derive(Debug, Clone, Default)]
pub(crate) struct HoldTicket(Arc<TicketState>);

#[derive(Debug, Default)]
struct TicketState {
    reason: OnceLock<ReleaseReason>,
    ended: CancellationToken,
    settled: CancellationToken,
}

impl HoldTicket {
    /// Ends the hold. The first reason counts.
    pub(crate) fn end(&self, reason: ReleaseReason) {
        let _ = self.0.reason.set(reason);
        self.0.ended.cancel();
    }

    fn is_ended(&self) -> bool {
        self.0.ended.is_cancelled()
    }

    async fn ended(self) {
        self.0.ended.cancelled().await;
    }

    /// Nothing is left to release: the release ran, or the handler never got the hold.
    pub(crate) fn settle(&self) {
        self.0.settled.cancel();
    }

    pub(crate) fn is_settled(&self) -> bool {
        self.0.settled.is_cancelled()
    }

    /// Waits until nothing is left to release.
    pub(crate) async fn settled(self) {
        self.0.settled.cancelled().await;
    }
}

/// What the handler of an entity is called with.
enum Call {
    /// A command of a Remote, to parse.
    Command {
        cmd_id: String,
        params: Map<String, Value>,
    },
    /// The start of a hold, or its end with the reason.
    Held {
        command: String,
        release: Option<ReleaseReason>,
    },
}

type CallFuture = Pin<Box<dyn Future<Output = Result<(), CommandError>> + Send>>;
/// Parses a command id and parameters for the kind of an entity and calls its handler.
type ErasedHandler = Box<dyn Fn(Call) -> CallFuture + Send + Sync>;

/// The handler of an entity for a lane.
struct Registration {
    key: u64,
    handler: ErasedHandler,
    /// Cancelled when the entity is removed or was not added after all.
    removed: CancellationToken,
}

/// A handler registered in a lane.
pub(crate) struct Registered {
    /// The number the commands of the entity carry.
    pub(crate) key: u64,
    /// Cancel it when the entity is removed or was not added after all.
    pub(crate) removed: CancellationToken,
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
    /// command may take from its arrival, waiting included.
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

    /// Registers the handler of an entity. Every registration has a number of its own, so a
    /// second entity with the same id never takes the commands of the first.
    pub(crate) async fn register<K: EntityKind>(
        &self,
        entity: EntityHandle<K>,
        handler: impl CommandHandler<K>,
    ) -> Result<Registered, Error> {
        let key = NEXT_KEY.fetch_add(1, Ordering::Relaxed);
        let removed = CancellationToken::new();
        let registration = Registration {
            key,
            handler: erase(entity, handler),
            removed: removed.clone(),
        };
        let sent = self.control.send(registration).await;
        sent.map(|()| Registered { key, removed })
            .map_err(|_| Error::Stopped)
    }
}

fn erase<K: EntityKind>(entity: EntityHandle<K>, handler: impl CommandHandler<K>) -> ErasedHandler {
    let handler = Arc::new(handler);
    Box::new(move |call| {
        let (entity, handler) = (entity.clone(), handler.clone());
        Box::pin(async move {
            let command = match call {
                Call::Command { cmd_id, params } => K::parse_command(&cmd_id, params)?,
                Call::Held { command, release } => K::held(command, release)
                    .ok_or_else(|| CommandError::NotImplemented("press and hold".into()))?,
            };
            handler.command(&entity, command).await
        })
    })
}

/// The handlers of a lane by registration, and the removals it waits for.
#[derive(Default)]
struct Handlers {
    entries: HashMap<u64, Arc<ErasedHandler>>,
    removals: FuturesUnordered<Pin<Box<dyn Future<Output = u64> + Send>>>,
}

impl Handlers {
    fn accept(&mut self, registration: Registration) {
        let Registration {
            key,
            handler,
            removed,
        } = registration;
        if removed.is_cancelled() {
            return;
        }
        self.entries.insert(key, Arc::new(handler));
        self.removals.push(Box::pin(async move {
            removed.cancelled_owned().await;
            key
        }));
    }
}

/// What a lane takes besides its jobs: the registrations, while it waits and while a handler
/// runs.
struct Control {
    handlers: Handlers,
    control: mpsc::Receiver<Registration>,
    open: bool,
}

impl Control {
    /// Runs `call` to its end, taking registrations and removals meanwhile: a handler may add
    /// entities to its own device.
    async fn drive<T>(&mut self, call: impl Future<Output = T>) -> T {
        tokio::pin!(call);
        loop {
            tokio::select! {
                biased;
                result = &mut call => break result,
                Some(key) = self.handlers.removals.next() => {
                    self.handlers.entries.remove(&key);
                }
                registration = self.control.recv(), if self.open => match registration {
                    Some(registration) => self.handlers.accept(registration),
                    None => self.open = false,
                },
            }
        }
    }
}

/// A hold whose handler got the `Hold`, and waits for its `Release`.
struct Active {
    handler: Arc<ErasedHandler>,
    entity_id: String,
    command: String,
    ticket: HoldTicket,
}

impl Active {
    /// Gives the handler the release: with the reason the hold ended with, else `fallback`.
    /// Its result is only logged.
    async fn release(self, control: &mut Control, deadline: Duration, fallback: ReleaseReason) {
        self.ticket.end(fallback);
        let reason = self.ticket.0.reason.get().copied().unwrap_or(fallback);
        debug!(
            entity = self.entity_id,
            command = self.command,
            ?reason,
            "release"
        );
        let call = Call::Held {
            command: self.command,
            release: Some(reason),
        };
        let due = Instant::now() + deadline;
        let name = IntgRemoteCommand::StopSend.as_ref();
        control
            .drive(execute(self.handler, &self.entity_id, name, call, due))
            .await
            .ok();
        self.ticket.settle();
    }
}

/// Executes the jobs of a lane until its job queue is closed. Reports the result of every job
/// to the engine.
///
/// Registrations and removals are taken also while a handler runs: a handler may add entities
/// to its own device. A hold whose handler got the `Hold` owns the lane until its `Release`
/// ran: before any other command of the lane, at its removal, and when the queue closes.
async fn run(
    engine: mpsc::Sender<Command>,
    mut jobs: mpsc::Receiver<Job>,
    control: mpsc::Receiver<Registration>,
    deadline: Duration,
) {
    let mut control = Control {
        handlers: Handlers::default(),
        control,
        open: true,
    };
    let mut active: Option<Active> = None;
    loop {
        let ended = active.as_ref().map(|active| active.ticket.clone());
        let ended = async move {
            match ended {
                Some(ticket) => ticket.ended().await,
                None => std::future::pending().await,
            }
        };
        let job = tokio::select! {
            // Handlers first: an entity is registered here before the engine knows it, so its
            // first command must find the handler.
            biased;
            Some(key) = control.handlers.removals.next() => {
                control.handlers.entries.remove(&key);
                continue;
            }
            registration = control.control.recv(), if control.open => {
                match registration {
                    Some(registration) => control.handlers.accept(registration),
                    None => control.open = false,
                }
                continue;
            }
            () = ended => {
                if let Some(held) = active.take() {
                    held.release(&mut control, deadline, ReleaseReason::Released).await;
                }
                continue;
            }
            job = jobs.recv() => match job {
                Some(job) => job,
                None => {
                    if let Some(held) = active.take() {
                        held.release(&mut control, deadline, ReleaseReason::Shutdown).await;
                    }
                    break;
                }
            },
        };

        // A hold owns the lane: no other command runs before its release.
        if let Some(held) = active.take() {
            held.release(&mut control, deadline, ReleaseReason::Replaced)
                .await;
        }

        let Job {
            conn,
            req_id,
            key,
            entity_id,
            cmd_id,
            params,
            arrived,
            hold,
        } = job;
        let due = arrived + deadline;
        let result = match control.handlers.entries.get(&key).cloned() {
            // The hold ended while it waited: the device is never told to hold the key, and
            // nothing follows. The request was a held button, not a command that failed.
            Some(_) if hold.as_ref().is_some_and(|held| held.ticket.is_ended()) => Ok(()),
            // The Remote stopped waiting while the command waited behind others: it is not run
            // late, such as a volume step long after the press.
            Some(_) if Instant::now() >= due => {
                warn!(
                    entity = entity_id,
                    cmd_id, "the command waited too long and is not run"
                );
                Err(CommandError::Timeout)
            }
            Some(handler) => {
                let call = match &hold {
                    Some(held) => Call::Held {
                        command: held.command.clone(),
                        release: None,
                    },
                    None => Call::Command {
                        cmd_id: cmd_id.clone(),
                        params,
                    },
                };
                let call = execute(handler.clone(), &entity_id, &cmd_id, call, due);
                let result = control.drive(call).await;
                // Whatever the outcome: the device may have started the long press.
                if let Some(held) = hold.as_ref() {
                    active = Some(Active {
                        handler,
                        entity_id: entity_id.clone(),
                        command: held.command.clone(),
                        ticket: held.ticket.clone(),
                    });
                }
                result
            }
            // The entity was removed while the command waited, or added again since.
            None => Err(CommandError::NotFound(format!("entity {entity_id}"))),
        };
        // A hold whose handler was not called has nothing to release.
        if let Some(held) = hold
            && active.is_none()
        {
            held.ticket.settle();
        }
        let finished = Input::CommandFinished {
            conn,
            req_id,
            result,
        };
        if engine.send(Command::Input(finished)).await.is_err() {
            if let Some(held) = active.take() {
                held.release(&mut control, deadline, ReleaseReason::Shutdown)
                    .await;
            }
            break;
        }
    }
}

async fn execute(
    handler: Arc<ErasedHandler>,
    entity_id: &str,
    name: &str,
    call: Call,
    due: Instant,
) -> Result<(), CommandError> {
    // The handler is driver code: neither a panic nor a hang may stop the lane. Unwind safety:
    // after a panic the handler is only called again, with a new command.
    let call = AssertUnwindSafe(async { handler(call).await }).catch_unwind();
    match tokio::time::timeout_at(due, call).await {
        // The Remote gets the error, the log keeps it: a failure as a warning, an answer such
        // as an invalid parameter or an unknown command for debugging.
        Ok(Ok(Err(failure @ CommandError::Failed(_)))) => {
            warn!(entity = entity_id, cmd_id = name, error = %failure, "the command failed");
            Err(failure)
        }
        Ok(Ok(Err(answer))) => {
            debug!(entity = entity_id, cmd_id = name, error = %answer, "the command was refused");
            Err(answer)
        }
        Ok(Ok(Ok(()))) => Ok(()),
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
        /// The live registration of each entity.
        registered: HashMap<&'static str, Registered>,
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
                registered: HashMap::new(),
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
            let registered = self.lane.register(entity, handler).await.unwrap();
            self.registered.insert(id, registered);
        }

        /// A job for a command that arrives now.
        fn job(&mut self, entity_id: &str, cmd_id: &str) -> Job {
            self.next_req_id += 1;
            // An entity that was never registered has a number no registration has.
            let key = self.registered.get(entity_id).map_or(0, |r| r.key);
            Job {
                conn: 7,
                req_id: self.next_req_id,
                key,
                entity_id: entity_id.to_owned(),
                cmd_id: cmd_id.to_owned(),
                params: Map::new(),
                arrived: Instant::now(),
                hold: None,
            }
        }

        async fn send(&mut self, entity_id: &str, cmd_id: &str) -> u32 {
            let job = self.job(entity_id, cmd_id);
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

    /// What is logged on this thread, where the test and the lane run, while the guard lives.
    fn capture_log() -> (Arc<Mutex<Vec<u8>>>, tracing::subscriber::DefaultGuard) {
        #[derive(Clone)]
        struct Writer(Arc<Mutex<Vec<u8>>>);
        impl std::io::Write for Writer {
            fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
                self.0.lock().unwrap().extend_from_slice(buf);
                Ok(buf.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let log = Arc::new(Mutex::new(Vec::new()));
        let writer = Writer(log.clone());
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::DEBUG)
            .with_ansi(false)
            .with_writer(move || writer.clone())
            .finish();
        (log, tracing::subscriber::set_default(subscriber))
    }

    #[tokio::test]
    async fn errors_are_reported() {
        let (log, _guard) = capture_log();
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
        // The log names the entity, the command and the error.
        let log = String::from_utf8(log.lock().unwrap().clone()).unwrap();
        let line = log.lines().find(|l| l.contains("cmd_id=\"off\"")).unwrap();
        assert!(
            line.contains("DEBUG") && line.contains("entity=\"a\""),
            "{line}"
        );
        assert!(line.contains("offline"), "{line}");
    }

    #[tokio::test(start_paused = true)]
    async fn a_hanging_handler_times_out_and_the_next_command_runs() {
        let mut lane = Fixture::start().await;
        let toggle = lane.send("a", "toggle").await;
        assert_eq!(lane.result().await, (toggle, Err(CommandError::Timeout)));
        let on = lane.send("b", "on").await;
        assert_eq!(lane.result().await, (on, Ok(())));
        assert_eq!(*lane.handled.lock().unwrap(), ["b"]);
    }

    #[tokio::test(start_paused = true)]
    async fn the_time_a_command_waits_counts_toward_its_deadline() {
        let mut lane = Fixture::start().await;
        // `toggle` hangs for the whole deadline: `on` behind it waited as long, and is not run.
        let toggle = lane.send("a", "toggle").await;
        let late = lane.send("b", "on").await;
        assert_eq!(lane.result().await, (toggle, Err(CommandError::Timeout)));
        assert_eq!(lane.result().await, (late, Err(CommandError::Timeout)));
        assert!(lane.handled.lock().unwrap().is_empty());

        // A command that waited 95 of its 100 ms has 5 ms left: `on` takes 10 ms.
        let start = Instant::now();
        let mut job = lane.job("b", "on");
        job.arrived = start - Duration::from_millis(95);
        let waited = job.req_id;
        lane.jobs.send(job).await.unwrap();
        assert_eq!(lane.result().await, (waited, Err(CommandError::Timeout)));
        assert_eq!(start.elapsed(), Duration::from_millis(5));
    }

    #[tokio::test]
    async fn a_panicking_handler_fails_and_the_next_command_runs() {
        let mut lane = Fixture::start().await;
        let handler = |_: EntityHandle<Switch>, command: SwitchCommand| async move {
            assert!(command != SwitchCommand::Off, "off is not possible");
            Ok(())
        };
        let entity = EntityHandle::<Switch>::new("fragile", lane.engine_tx.clone());
        let registered = lane.lane.register(entity, handler).await.unwrap();
        lane.registered.insert("fragile", registered);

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
        lane.registered["a"].removed.cancel();

        // The first command may have started before the removal.
        assert_eq!(lane.result().await.0, running);
        assert_eq!(lane.result().await, (waiting, not_found("a")));
        assert_eq!(lane.result().await, (other, Ok(())));
    }

    #[tokio::test]
    async fn a_failed_second_registration_leaves_the_first_one_working() {
        let mut lane = Fixture::start().await;
        let first = lane.registered.remove("a").unwrap();
        // The second add of `a` registers and is rejected by the engine, which cancels it.
        lane.register("a").await;
        lane.registered["a"].removed.cancel();
        lane.registered.insert("a", first);

        let on = lane.send("a", "on").await;
        assert_eq!(lane.result().await, (on, Ok(())));
        assert_eq!(*lane.handled.lock().unwrap(), ["a"]);
    }

    #[tokio::test]
    async fn waiting_commands_do_not_reach_an_entity_added_again() {
        let mut lane = Fixture::start().await;
        let running = lane.send("b", "on").await;
        let waiting = lane.send("a", "on").await;
        // Removed and added again while the command waits.
        lane.registered["a"].removed.cancel();
        lane.register("a").await;
        let new = lane.send("a", "on").await;

        assert_eq!(lane.result().await, (running, Ok(())));
        assert_eq!(lane.result().await, (waiting, not_found("a")));
        assert_eq!(lane.result().await, (new, Ok(())));
        assert_eq!(*lane.handled.lock().unwrap(), ["b", "a"]);
    }

    #[tokio::test]
    async fn a_handler_registers_more_handlers_than_the_queue_holds() {
        let mut lane = Fixture::start().await;
        let (inner, engine_tx) = (lane.lane.clone(), lane.engine_tx.clone());
        let added = Arc::new(Mutex::new(Vec::new()));
        let keep = added.clone();
        let rescan = move |_: EntityHandle<Switch>, _: SwitchCommand| {
            let (lane, engine_tx, added) = (inner.clone(), engine_tx.clone(), keep.clone());
            async move {
                for n in 0..CONTROL_QUEUE * 3 {
                    let entity =
                        EntityHandle::<Switch>::new(&format!("found-{n}"), engine_tx.clone());
                    let handler = |_: EntityHandle<Switch>, _: SwitchCommand| async { Ok(()) };
                    let registered = lane.register(entity, handler).await.unwrap();
                    added.lock().unwrap().push(registered);
                }
                Ok(())
            }
        };
        let entity = EntityHandle::<Switch>::new("scanner", lane.engine_tx.clone());
        let registered = lane.lane.register(entity, rescan).await.unwrap();
        lane.registered.insert("scanner", registered);

        let scan = lane.send("scanner", "on").await;
        assert_eq!(lane.result().await, (scan, Ok(())));
        assert_eq!(added.lock().unwrap().len(), CONTROL_QUEUE * 3);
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
            key: 0,
            entity_id: "a".to_owned(),
            cmd_id: "on".to_owned(),
            params: Map::new(),
            arrived: Instant::now(),
            hold: None,
        };
        jobs.send(job).await.unwrap();
        assert!(engine.recv().await.is_some());

        // The lane task ends and drops the handlers with their engine senders.
        drop(jobs);
        assert!(engine.recv().await.is_none());
    }

    mod holds {
        use super::*;
        use crate::entity::{Remote, RemoteCommand};

        /// A lane with the remote `r`, whose handler logs each command, and fails a `Hold` of
        /// `FAIL`.
        struct Holds {
            lane: Lane,
            jobs: mpsc::Sender<Job>,
            engine: mpsc::Receiver<Command>,
            log: Arc<Mutex<Vec<String>>>,
            registered: Registered,
            next_req_id: u32,
        }

        impl Holds {
            async fn start() -> Self {
                let (engine_tx, engine) = mpsc::channel(64);
                let lane = Lane::spawn(engine_tx.clone(), DEADLINE);
                let log: Arc<Mutex<Vec<String>>> = Arc::default();
                let logged = log.clone();
                let handler = move |_: EntityHandle<Remote>, command: RemoteCommand| {
                    let log = logged.clone();
                    async move {
                        let line = match command {
                            RemoteCommand::Hold { command } if command == "FAIL" => {
                                log.lock().unwrap().push("hold FAIL".into());
                                return Err(CommandError::Failed("refused".into()));
                            }
                            RemoteCommand::Hold { command } => format!("hold {command}"),
                            RemoteCommand::Release { command, reason } => {
                                format!("release {command} {reason:?}")
                            }
                            RemoteCommand::Send { command, .. } => format!("send {command}"),
                            other => format!("{other:?}"),
                        };
                        log.lock().unwrap().push(line);
                        Ok(())
                    }
                };
                let entity = EntityHandle::<Remote>::new("r", engine_tx);
                let registered = lane.register(entity, handler).await.unwrap();
                Self {
                    jobs: lane.jobs(),
                    lane,
                    engine,
                    log,
                    registered,
                    next_req_id: 0,
                }
            }

            fn job(&mut self, command: &str, hold: Option<&HoldTicket>) -> Job {
                self.next_req_id += 1;
                let mut params = Map::new();
                params.insert("command".into(), command.into());
                Job {
                    conn: 7,
                    req_id: self.next_req_id,
                    key: self.registered.key,
                    entity_id: "r".into(),
                    cmd_id: "send_cmd".into(),
                    params,
                    arrived: Instant::now(),
                    hold: hold.map(|ticket| HeldJob {
                        command: command.into(),
                        ticket: ticket.clone(),
                    }),
                }
            }

            /// Sends a hold of `command`; returns its ticket.
            async fn hold(&mut self, command: &str) -> HoldTicket {
                let ticket = HoldTicket::default();
                let job = self.job(command, Some(&ticket));
                self.jobs.send(job).await.unwrap();
                ticket
            }

            async fn send(&mut self, command: &str) {
                let job = self.job(command, None);
                self.jobs.send(job).await.unwrap();
            }

            async fn result(&mut self) -> Result<(), CommandError> {
                match self.engine.recv().await {
                    Some(Command::Input(Input::CommandFinished { result, .. })) => result,
                    _ => panic!("the lane reports a finished command"),
                }
            }

            fn log(&self) -> Vec<String> {
                self.log.lock().unwrap().clone()
            }
        }

        async fn settled(ticket: &HoldTicket) {
            let settled = ticket.clone().settled();
            tokio::time::timeout(Duration::from_secs(5), settled)
                .await
                .expect("the hold is settled");
        }

        #[tokio::test]
        async fn a_hold_is_released_when_it_ends() {
            let mut lane = Holds::start().await;
            let ticket = lane.hold("UP").await;
            assert_eq!(lane.result().await, Ok(()));
            assert!(!ticket.is_settled());
            ticket.end(ReleaseReason::Released);
            settled(&ticket).await;
            assert_eq!(lane.log(), ["hold UP", "release UP Released"]);
        }

        #[tokio::test]
        async fn a_hold_owns_the_lane_until_its_release() {
            let mut lane = Holds::start().await;
            let ticket = lane.hold("UP").await;
            lane.result().await.unwrap();
            // The engine has not ended it: the next command of the lane does, first.
            lane.send("MUTE").await;
            lane.result().await.unwrap();
            assert!(ticket.is_settled());
            assert_eq!(lane.log(), ["hold UP", "release UP Replaced", "send MUTE"]);
        }

        #[tokio::test]
        async fn a_hold_that_ended_while_it_waited_is_not_started() {
            let mut lane = Holds::start().await;
            let ticket = lane.hold("UP").await;
            ticket.end(ReleaseReason::Released);
            // Answered, but the device is never told to hold the key.
            lane.send("x").await;
            assert_eq!(lane.result().await, Ok(()));
            lane.result().await.unwrap();
            assert!(ticket.is_settled());
            assert_eq!(lane.log(), ["send x"]);
        }

        #[tokio::test]
        async fn a_hold_that_failed_is_released_too() {
            let mut lane = Holds::start().await;
            let ticket = lane.hold("FAIL").await;
            assert!(lane.result().await.is_err());
            ticket.end(ReleaseReason::KeepAliveTimeout);
            settled(&ticket).await;
            assert_eq!(lane.log(), ["hold FAIL", "release FAIL KeepAliveTimeout"]);
        }

        #[tokio::test]
        async fn a_hold_is_released_when_its_entity_is_removed() {
            let mut lane = Holds::start().await;
            let ticket = lane.hold("UP").await;
            lane.result().await.unwrap();
            // The engine ends the hold with the reason, then the lane forgets the handler.
            ticket.end(ReleaseReason::Removed);
            lane.registered.removed.cancel();
            settled(&ticket).await;
            assert_eq!(lane.log(), ["hold UP", "release UP Removed"]);
        }

        #[tokio::test]
        async fn a_hold_is_released_when_the_lane_ends() {
            let mut lane = Holds::start().await;
            let ticket = lane.hold("UP").await;
            lane.result().await.unwrap();
            let Holds {
                lane: inner,
                jobs,
                log,
                ..
            } = lane;
            drop((inner, jobs));
            settled(&ticket).await;
            assert_eq!(*log.lock().unwrap(), ["hold UP", "release UP Shutdown"]);
        }
    }
}
