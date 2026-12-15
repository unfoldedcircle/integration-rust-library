//! Capability `connection-supervisor`.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use common::Driver;
use serde_json::{Value, json};
use tokio::sync::mpsc;
use ucr_integration::DeviceHandle;
use ucr_integration::entity::{CommandError, EntityHandle, Switch, SwitchCommand, SwitchState};
use ucr_integration::supervisor::{ConnectError, Link, Supervisor};
use ucr_integration_testing::RemoteSimulator;

const SILENCE: Duration = Duration::from_millis(150);
const SOON: Duration = Duration::from_secs(2);

async fn ignore(_: EntityHandle<Switch>, _: SwitchCommand) -> Result<(), CommandError> {
    Ok(())
}

/// A driver with the device `tv` and its entity `power`, which is on.
async fn driver() -> (Driver, DeviceHandle) {
    let driver = Driver::start().await;
    let tv = driver.handle.add_device("tv").await.unwrap();
    let handler = ignore as fn(EntityHandle<Switch>, SwitchCommand) -> _;
    let power = Switch::entity("power", "Power").with_attributes(SwitchState::On);
    tv.add_entity(power, handler).await.unwrap();
    (driver, tv)
}

/// A Remote that uses the device.
async fn remote(driver: &Driver) -> RemoteSimulator {
    let mut remote = RemoteSimulator::connect(driver.addr).await.unwrap();
    // Read before the subscription, so that it sends the state as an event.
    remote.request("get_entity_states", None).await.unwrap();
    let ids = json!({ "entity_ids": ["power"] });
    let response = remote.request("subscribe_events", Some(ids)).await.unwrap();
    assert_eq!(response["code"], 200);
    // The state the entity has when the Remote subscribes, before the device is used.
    let event = remote.expect_event("entity_change").await.unwrap();
    assert_eq!(event["msg_data"]["entity_id"], "power");
    remote
}

/// The state of the driver itself, which a supervisor never changes.
async fn device_state(remote: &mut RemoteSimulator) -> String {
    remote.send_request("get_device_state", None).await.unwrap();
    let event = remote.expect_event("device_state").await.unwrap();
    event["msg_data"]["state"].as_str().unwrap().to_owned()
}

/// The states of the entity in the events until the driver is silent. Any other event has
/// to be the unchanged state of the driver.
async fn entity_states(remote: &mut RemoteSimulator) -> Vec<Value> {
    let mut states = Vec::new();
    while let Ok(message) = tokio::time::timeout(SILENCE, remote.next_message()).await {
        let message = message.unwrap();
        if message["msg"] == "entity_change" {
            states.push(message["msg_data"]["attributes"]["state"].clone());
        } else {
            assert_eq!(message["msg"], "device_state", "{message}");
            assert_eq!(message["msg_data"]["state"], "CONNECTED", "{message}");
        }
    }
    states
}

async fn entity_state(remote: &mut RemoteSimulator) -> Value {
    let event = remote.expect_event("entity_change").await.unwrap();
    event["msg_data"]["attributes"]["state"].clone()
}

/// What a connect function reports to its test.
type Reports = mpsc::UnboundedReceiver<&'static str>;

async fn next(reports: &mut Reports) -> &'static str {
    let report = tokio::time::timeout(SOON, reports.recv()).await;
    report.expect("a report in time").unwrap()
}

async fn nothing(reports: &mut Reports) {
    let report = tokio::time::timeout(SILENCE, reports.recv()).await;
    assert!(report.is_err(), "unexpected report: {report:?}");
}

fn unreachable() -> ConnectError {
    ConnectError::Unreachable("no answer".into())
}

/// Connects, and stays until it is released.
async fn stay(link: Link, report: mpsc::UnboundedSender<&'static str>) -> Result<(), ConnectError> {
    link.connected().await;
    report.send("connected").unwrap();
    loop {
        tokio::select! {
            () = link.released() => break,
            () = link.woken() => report.send("woken").unwrap(),
        }
    }
    report.send("closed").unwrap();
    Ok(())
}

#[tokio::test]
async fn the_device_is_connected_while_a_remote_uses_it() {
    let (driver, tv) = driver().await;
    let (report, mut reports) = mpsc::unbounded_channel();
    Supervisor::new(&tv).run(move |link| stay(link, report.clone()));
    nothing(&mut reports).await;

    // The entity keeps its state while the device connects: nothing is sent.
    let mut remote = remote(&driver).await;
    assert_eq!(next(&mut reports).await, "connected");
    assert!(entity_states(&mut remote).await.is_empty());

    // Standby closes the connection, and the entity keeps its state.
    remote.send_event("enter_standby", None).await.unwrap();
    assert_eq!(next(&mut reports).await, "closed");
    remote.send_event("exit_standby", None).await.unwrap();
    assert_eq!(next(&mut reports).await, "connected");
    // The device connected again, and the entity kept its state all the time.
    let states = entity_states(&mut remote).await;
    assert!(states.is_empty(), "{states:?}");
    // The driver itself was connected all the time.
    assert_eq!(device_state(&mut remote).await, "CONNECTED");

    // A second Remote: the connect function is told, and stays.
    let _second = self::remote(&driver).await;
    assert_eq!(next(&mut reports).await, "woken");
    nothing(&mut reports).await;

    // The device is removed.
    tv.remove().await.unwrap();
    assert_eq!(next(&mut reports).await, "closed");
}

#[tokio::test]
async fn a_device_that_cannot_be_reached_is_tried_again_with_a_growing_delay() {
    let (driver, tv) = driver().await;
    let (report, mut reports) = mpsc::unbounded_channel();
    let attempts = Arc::new(AtomicUsize::new(0));
    let started = Arc::new(std::sync::Mutex::new(Vec::new()));
    let times = started.clone();
    Supervisor::new(&tv)
        .backoff(Duration::from_millis(200), Duration::from_secs(1))
        .run(move |link| {
            let attempt = attempts.fetch_add(1, Ordering::Relaxed);
            times.lock().unwrap().push(Instant::now());
            let report = report.clone();
            async move {
                match attempt {
                    0..3 => Err(unreachable()),
                    _ => stay(link, report).await,
                }
            }
        });

    // Connecting or unreachable: the entity is unavailable until an attempt succeeds, and
    // the driver itself stays connected.
    let mut remote = remote(&driver).await;
    assert_eq!(entity_state(&mut remote).await, "UNAVAILABLE");
    assert_eq!(device_state(&mut remote).await, "CONNECTED");
    assert_eq!(next(&mut reports).await, "connected");
    assert_eq!(entity_states(&mut remote).await, ["ON"]);

    // 200 ms, 400 ms and 800 ms, each shortened by up to a fifth.
    let started = started.lock().unwrap().clone();
    let delays: Vec<_> = started.windows(2).map(|w| w[1] - w[0]).collect();
    assert_eq!(delays.len(), 3);
    for (delay, full) in delays.iter().zip([200, 400, 800]) {
        let full = Duration::from_millis(full);
        assert!(*delay >= full * 4 / 5, "{delays:?}");
        assert!(*delay < full + Duration::from_millis(150), "{delays:?}");
    }
}

#[tokio::test]
async fn a_wake_or_a_retry_ends_the_wait() {
    let (driver, tv) = driver().await;
    let (report, mut reports) = mpsc::unbounded_channel();
    let supervisor = Supervisor::new(&tv)
        .backoff(Duration::from_secs(60), Duration::from_secs(60))
        .run(move |_| {
            report.send("attempt").unwrap();
            async { Err(unreachable()) }
        });

    let mut remote = remote(&driver).await;
    assert_eq!(next(&mut reports).await, "attempt");
    nothing(&mut reports).await;

    supervisor.retry();
    assert_eq!(next(&mut reports).await, "attempt");
    nothing(&mut reports).await;

    // The Remote sleeps: nothing. It wakes up: an attempt at once.
    remote.send_event("enter_standby", None).await.unwrap();
    nothing(&mut reports).await;
    remote.send_event("exit_standby", None).await.unwrap();
    assert_eq!(next(&mut reports).await, "attempt");
    nothing(&mut reports).await;

    // A second Remote starts to use the device.
    let _second = self::remote(&driver).await;
    assert_eq!(next(&mut reports).await, "attempt");
}

#[tokio::test]
async fn a_wake_after_the_delay_starts_the_delays_over() {
    let (driver, tv) = driver().await;
    let (report, mut reports) = mpsc::unbounded_channel();
    Supervisor::new(&tv)
        .backoff(Duration::from_millis(100), Duration::from_secs(2))
        .run(move |_| {
            report.send(Instant::now()).unwrap();
            async { Err(unreachable()) }
        });
    let attempt = async |reports: &mut mpsc::UnboundedReceiver<Instant>| {
        let attempt = tokio::time::timeout(SOON, reports.recv()).await;
        attempt.expect("an attempt in time").unwrap()
    };

    // Attempts at once, after 100, 200 and 400 ms: the next waits 800 ms.
    let mut remote = remote(&driver).await;
    for _ in 0..4 {
        attempt(&mut reports).await;
    }
    // The Remote sleeps through the end of that delay, and wakes up.
    remote.send_event("enter_standby", None).await.unwrap();
    tokio::time::sleep(Duration::from_millis(1_000)).await;
    remote.send_event("exit_standby", None).await.unwrap();
    let woken = attempt(&mut reports).await;
    // The delays start over: 100 ms, not 1.6 s.
    let next = attempt(&mut reports).await;
    assert!(
        next - woken < Duration::from_millis(500),
        "{:?}",
        next - woken
    );
}

/// Runs a supervisor whose connect function takes `takes` and fails, and returns when each
/// attempt started and ended.
async fn timed_attempts(
    initial: Duration,
    takes: Duration,
    count: usize,
) -> Vec<(Instant, Instant)> {
    let (driver, tv) = driver().await;
    let (report, mut reports) = mpsc::unbounded_channel();
    Supervisor::new(&tv)
        .backoff(initial, Duration::from_secs(1))
        .run(move |_| {
            let report = report.clone();
            async move {
                let started = Instant::now();
                tokio::time::sleep(takes).await;
                report.send((started, Instant::now())).unwrap();
                Err(unreachable())
            }
        });
    let _remote = remote(&driver).await;
    let mut attempts = Vec::new();
    for _ in 0..count {
        let attempt = tokio::time::timeout(SOON, reports.recv()).await;
        attempts.push(attempt.expect("an attempt in time").unwrap());
    }
    attempts
}

#[tokio::test]
async fn attempts_are_never_made_in_a_tight_loop() {
    // No delay asked for: 50 ms at least between an attempt and the next.
    let attempts = timed_attempts(Duration::ZERO, Duration::ZERO, 4).await;
    for pair in attempts.windows(2) {
        let gap = pair[1].0 - pair[0].1;
        assert!(gap >= Duration::from_millis(45), "{gap:?}");
    }
}

#[tokio::test]
async fn the_delay_counts_from_the_start_of_the_attempt() {
    // A connect that takes 300 ms with a delay of 200 ms: the next attempt follows after
    // the least gap, not 200 ms after the end.
    let attempts = timed_attempts(Duration::from_millis(200), Duration::from_millis(300), 2).await;
    let gap = attempts[1].0 - attempts[0].1;
    assert!(gap < Duration::from_millis(150), "{gap:?}");
    assert!(gap >= Duration::from_millis(45), "{gap:?}");
}

#[tokio::test]
async fn a_retry_while_an_attempt_runs_is_not_lost() {
    let (driver, tv) = driver().await;
    let (report, mut reports) = mpsc::unbounded_channel();
    let release = Arc::new(tokio::sync::Notify::new());
    let attempt_ends = release.clone();
    let supervisor = Supervisor::new(&tv)
        .backoff(Duration::from_secs(60), Duration::from_secs(60))
        .run(move |_| {
            report.send("attempt").unwrap();
            let attempt_ends = attempt_ends.clone();
            // The first attempt fails when the test says so, with the old credentials.
            async move {
                attempt_ends.notified().await;
                Err(ConnectError::Unauthorized("old credentials".into()))
            }
        });

    let _remote = remote(&driver).await;
    assert_eq!(next(&mut reports).await, "attempt");
    // New credentials while the attempt with the old ones runs.
    supervisor.retry();
    release.notify_one();
    // Refused credentials wait for a wake or a retry: the retry counts.
    assert_eq!(next(&mut reports).await, "attempt");
}

#[tokio::test]
async fn a_connect_that_is_not_up_ends_at_once_on_release() {
    let (driver, tv) = driver().await;
    let (report, mut reports) = mpsc::unbounded_channel();
    struct Ended(mpsc::UnboundedSender<&'static str>);
    impl Drop for Ended {
        fn drop(&mut self) {
            let _ = self.0.send("ended");
        }
    }
    Supervisor::new(&tv).run(move |_| {
        report.send("attempt").unwrap();
        let ended = Ended(report.clone());
        // Hangs while it connects, and does not watch the release.
        async move {
            let _ended = ended;
            std::future::pending::<Result<(), ConnectError>>().await
        }
    });

    let mut remote = remote(&driver).await;
    assert_eq!(next(&mut reports).await, "attempt");
    // A quick standby: the attempt ends at once, not after the grace of five seconds.
    remote.send_event("enter_standby", None).await.unwrap();
    let ended = Instant::now();
    assert_eq!(next(&mut reports).await, "ended");
    remote.send_event("exit_standby", None).await.unwrap();
    assert_eq!(next(&mut reports).await, "attempt");
    assert!(
        ended.elapsed() < Duration::from_secs(1),
        "{:?}",
        ended.elapsed()
    );
}

#[tokio::test]
async fn refused_credentials_end_the_attempts() {
    let (driver, tv) = driver().await;
    let (report, mut reports) = mpsc::unbounded_channel();
    let attempts = Arc::new(AtomicUsize::new(0));
    let supervisor = Supervisor::new(&tv)
        .backoff(Duration::from_millis(10), Duration::from_millis(10))
        .run(move |link| {
            let attempt = attempts.fetch_add(1, Ordering::Relaxed);
            let report = report.clone();
            async move {
                if attempt < 2 {
                    report.send("refused").unwrap();
                    return Err(ConnectError::Unauthorized("wrong PIN".into()));
                }
                stay(link, report).await
            }
        });

    let mut remote = remote(&driver).await;
    assert_eq!(next(&mut reports).await, "refused");
    assert_eq!(entity_state(&mut remote).await, "UNAVAILABLE");
    nothing(&mut reports).await;

    // A wake tries once more.
    remote.send_event("enter_standby", None).await.unwrap();
    remote.send_event("exit_standby", None).await.unwrap();
    assert_eq!(next(&mut reports).await, "refused");
    nothing(&mut reports).await;

    // The driver has new credentials.
    supervisor.retry();
    assert_eq!(next(&mut reports).await, "connected");
    assert_eq!(entity_state(&mut remote).await, "ON");
}

#[tokio::test]
async fn a_stable_connection_that_ends_is_made_again_at_once() {
    let (driver, tv) = driver().await;
    let (report, mut reports) = mpsc::unbounded_channel();
    let attempts = Arc::new(AtomicUsize::new(0));
    Supervisor::new(&tv)
        .backoff(Duration::from_secs(60), Duration::from_secs(60))
        .stable_after(Duration::ZERO)
        .run(move |link| {
            let attempt = attempts.fetch_add(1, Ordering::Relaxed);
            let report = report.clone();
            async move {
                if attempt == 0 {
                    // The device closes the connection.
                    link.connected().await;
                    report.send("closed by the device").unwrap();
                    return Ok(());
                }
                stay(link, report).await
            }
        });

    let mut remote = remote(&driver).await;
    assert_eq!(next(&mut reports).await, "closed by the device");
    // At once, although the delay is a minute.
    assert_eq!(next(&mut reports).await, "connected");
    // The entity kept its state all the time.
    let states = entity_states(&mut remote).await;
    assert!(states.is_empty(), "{states:?}");
}

#[tokio::test]
async fn stable_connections_that_end_at_once_are_not_made_in_a_tight_loop() {
    // Every connection counts as stable, and each ends as soon as it is up.
    let (driver, tv) = driver().await;
    let (report, mut reports) = mpsc::unbounded_channel();
    Supervisor::new(&tv)
        .stable_after(Duration::ZERO)
        .run(move |link| {
            let report = report.clone();
            async move {
                let started = Instant::now();
                link.connected().await;
                report.send((started, Instant::now())).unwrap();
                Ok(())
            }
        });
    let _remote = remote(&driver).await;
    let mut attempts = Vec::new();
    for _ in 0..4 {
        let attempt = tokio::time::timeout(SOON, reports.recv()).await;
        attempts.push(attempt.expect("an attempt in time").unwrap());
    }
    for pair in attempts.windows(2) {
        let gap = pair[1].0 - pair[0].1;
        assert!(gap >= Duration::from_millis(45), "{gap:?}");
    }
}

#[tokio::test]
async fn a_connection_that_ends_too_soon_is_not_made_again_at_once() {
    let (driver, tv) = driver().await;
    let (report, mut reports) = mpsc::unbounded_channel();
    Supervisor::new(&tv)
        .backoff(Duration::from_secs(60), Duration::from_secs(60))
        .run(move |link| {
            let report = report.clone();
            async move {
                link.connected().await;
                report.send("lost").unwrap();
                Err(unreachable())
            }
        });

    let mut remote = remote(&driver).await;
    assert_eq!(next(&mut reports).await, "lost");
    // Unreachable while the supervisor waits; connecting and connected change nothing.
    assert_eq!(entity_states(&mut remote).await, ["UNAVAILABLE"]);
    nothing(&mut reports).await;
}

#[tokio::test]
async fn a_function_that_panics_or_does_not_return_is_handled() {
    let (driver, tv) = driver().await;
    let (report, mut reports) = mpsc::unbounded_channel();
    let attempts = Arc::new(AtomicUsize::new(0));
    let ended = Arc::new(AtomicBool::new(false));
    struct Ended(Arc<AtomicBool>);
    impl Drop for Ended {
        fn drop(&mut self) {
            self.0.store(true, Ordering::Relaxed);
        }
    }
    let guard = ended.clone();
    Supervisor::new(&tv)
        .backoff(Duration::from_millis(10), Duration::from_millis(10))
        .release_grace(Duration::from_millis(50))
        .run(move |link| {
            let attempt = attempts.fetch_add(1, Ordering::Relaxed);
            let report = report.clone();
            let guard = Ended(guard.clone());
            async move {
                let _guard = guard;
                assert!(attempt > 0, "the first attempt panics");
                link.connected().await;
                report.send("connected").unwrap();
                // Ignores its release.
                std::future::pending::<()>().await;
                Ok(())
            }
        });

    let mut remote = remote(&driver).await;
    assert_eq!(next(&mut reports).await, "connected");
    assert_eq!(entity_state(&mut remote).await, "UNAVAILABLE");
    assert_eq!(entity_state(&mut remote).await, "ON");

    ended.store(false, Ordering::Relaxed);
    remote.send_event("enter_standby", None).await.unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(ended.load(Ordering::Relaxed));
    // Connected again when the Remote is back.
    remote.send_event("exit_standby", None).await.unwrap();
    assert_eq!(next(&mut reports).await, "connected");
}
