//! Keeping a device connected while a Remote uses it.
//!
//! A [`Supervisor`] runs the connect function of the driver while its device is
//! [wanted](crate::DeviceHandle::wanted), reports the connection of the device, and tries
//! again when the device cannot be reached. The function is all a driver writes: connect,
//! say that the connection is up, and stay until it is over.
//!
//! ```no_run
//! use ucr_integration::supervisor::{ConnectError, Link, Supervisor};
//!
//! # struct Tv;
//! # impl Tv {
//! #     async fn connect(_: &str) -> Result<Self, std::io::Error> { Ok(Self) }
//! #     async fn next_state(&mut self) -> Result<bool, std::io::Error> { Ok(true) }
//! #     async fn read_state(&mut self) {}
//! #     async fn close(self) {}
//! # }
//! async fn connection(link: Link) -> Result<(), ConnectError> {
//!     let unreachable = |error: std::io::Error| ConnectError::Unreachable(error.to_string());
//!     let mut tv = Tv::connect("192.168.1.20").await.map_err(unreachable)?;
//!     link.connected().await;
//!     loop {
//!         tokio::select! {
//!             // No Remote uses the device anymore.
//!             () = link.released() => {
//!                 tv.close().await;
//!                 return Ok(());
//!             }
//!             // A Remote woke up: what it shows may be old.
//!             () = link.woken() => tv.read_state().await,
//!             state = tv.next_state() => {
//!                 let _on = state.map_err(unreachable)?;
//!                 // Update the entities of the device.
//!             }
//!         }
//!     }
//! }
//!
//! # async fn example(handle: ucr_integration::IntegrationHandle) -> Result<(), ucr_integration::Error> {
//! let tv = handle.add_device("tv").await?;
//! Supervisor::new(&tv).run(connection);
//! # Ok(())
//! # }
//! ```
//!
//! # What Remotes see
//!
//! The supervisor reports every phase of the connection of the device, and Remotes see it
//! in the entities of the device. The state of the driver itself
//! ([`DeviceState`](crate::DeviceState)) is not touched.
//!
//! - The device is [connecting](DeviceConnection::Connecting) while an attempt runs. Its
//!   entities stay as they were: unavailable after the device was unreachable, else with
//!   their state.
//! - It is [connected](DeviceConnection::Connected) from [`Link::connected`] on, and the
//!   entities show their state.
//! - It is [unreachable](DeviceConnection::Unreachable), and its entities unavailable, after
//!   an attempt failed and while the supervisor waits for the next one.
//! - It is [disconnected](DeviceConnection::Disconnected) after the function closed a
//!   connection because no Remote uses the device. The entities keep their state.
//!
//! So a device that connects again when a Remote wakes up keeps the states of its entities.
//! A command that arrives before [`Link::connected`] finds no connection: answer it with
//! [`CommandError::ServiceUnavailable`](crate::entity::CommandError::ServiceUnavailable), as
//! the example `ws_device` does. Keep that moment short: connect first, read the state of
//! the device after [`Link::connected`].
//!
//! # When it tries again
//!
//! The first attempt is made at once, as is the one after a connection that was up for a
//! while. Each further attempt waits: half a second, then twice as long as before, up to 30
//! seconds ([`Supervisor::backoff`]). The delay counts from the start of the attempt that
//! failed, so a connect that took long is not followed by the full delay as well; from the
//! end of a connection that was up. Between the end of an attempt and the start of the next
//! one there are always at least 50 milliseconds.
//!
//! When a Remote starts to use the device (it wakes up, or asks to connect, for example), or
//! with [`SupervisorHandle::retry`], the next attempt is made at once and the delays start
//! over. An attempt that runs is not interrupted: if a Remote woke the device meanwhile and
//! the attempt fails, the next one follows at once. A connect function that waits long for a
//! device can also wait on [`Link::woken`] and start over itself.
//!
//! After [`ConnectError::Unauthorized`] the supervisor does not try again by itself, only at
//! such a wake or `retry`.
//!
//! A driver that runs its own connection state machine can read these numbers and the
//! formula in [`RetryPolicy`].

use std::collections::hash_map::RandomState;
use std::future::Future;
use std::hash::{BuildHasher, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use tokio::sync::watch;
use tokio::task::JoinHandle;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;
use tracing::{debug, error, info, warn};

use crate::device::Use;
use crate::{DeviceConnection, DeviceHandle, Wanted};

const INITIAL_DELAY: Duration = Duration::from_millis(500);
/// The least time between the end of an attempt and the start of the next one, and the
/// shortest delay [`Supervisor::backoff`] takes.
const MIN_GAP: Duration = Duration::from_millis(50);
const MAX_DELAY: Duration = Duration::from_secs(30);
/// How long a connection is up before the delays start over.
const STABLE_AFTER: Duration = Duration::from_secs(30);
/// How long the connect function has to return after it was released.
const RELEASE_GRACE: Duration = Duration::from_secs(5);
/// The largest part by which a delay is shortened at random.
const JITTER: f64 = 0.2;

/// Why a connection to a device is over, or was not made.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum ConnectError {
    /// The device cannot be reached, or the connection to it was lost. The supervisor tries
    /// again.
    #[error("the device cannot be reached: {0}")]
    Unreachable(String),
    /// The device refused the credentials of the driver. The supervisor does not try again
    /// by itself.
    #[error("the device refused the credentials: {0}")]
    Unauthorized(String),
}

/// When a connection is tried again: the policy of the [`Supervisor`], to read.
///
/// For a driver that runs its own connection state machine on the lifecycle of a device
/// ([`wanted`](crate::DeviceHandle::wanted), [`woken`](Link::woken),
/// [`set_connection`](crate::DeviceHandle::set_connection)) without a supervisor, so that its
/// devices try again as the supervisor's do, also when the library changes its numbers.
/// [`Default`] is the policy of [`Supervisor::new`]. No I/O.
///
/// ```
/// use std::time::Duration;
/// use ucr_integration::supervisor::RetryPolicy;
///
/// let policy = RetryPolicy::default();
/// // After the first failed attempt: half a second, shortened by up to a fifth.
/// assert_eq!(policy.delay(1, 0.0), Duration::from_millis(500));
/// assert!(policy.delay(1, 0.99) >= Duration::from_millis(400));
/// // A connection that was up for 30 seconds is made again at once when it ends.
/// assert!(policy.is_stable(Duration::from_secs(30)));
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RetryPolicy {
    initial: Duration,
    max: Duration,
    min_gap: Duration,
    stable_after: Duration,
    jitter: f64,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            initial: INITIAL_DELAY,
            max: MAX_DELAY,
            min_gap: MIN_GAP,
            stable_after: STABLE_AFTER,
            jitter: JITTER,
        }
    }
}

impl RetryPolicy {
    /// The delay before the second attempt: half a second.
    pub fn initial(&self) -> Duration {
        self.initial
    }

    /// The longest delay between attempts: 30 seconds.
    pub fn max(&self) -> Duration {
        self.max
    }

    /// The least time between the end of an attempt and the start of the next one, also after
    /// a stable connection, a wake or a retry: 50 milliseconds.
    pub fn min_gap(&self) -> Duration {
        self.min_gap
    }

    /// How long a connection has to be up to count as stable: 30 seconds. After a stable
    /// connection the next attempt is made at once and the delays start over.
    pub fn stable_after(&self) -> Duration {
        self.stable_after
    }

    /// The largest part by which a delay is shortened at random: a fifth, 0.2.
    pub fn jitter(&self) -> f64 {
        self.jitter
    }

    /// The delay before the next attempt, after `failed` attempts in a row that did not lead
    /// to a stable connection: the initial delay, doubled per further attempt, at most the
    /// maximum, shortened by `sample` times the jitter. `sample` is a random number in
    /// `0.0..1.0`, given by the caller so that the result can be tested; values outside are
    /// taken as the nearest end, and `NaN` as `0.0`, no shortening. The supervisor counts the delay from the start of an attempt
    /// that never connected, and from the end of a connection that was up.
    pub fn delay(&self, failed: u32, sample: f64) -> Duration {
        let doubled = 2_f64.powi(failed.saturating_sub(1).min(32).cast_signed());
        let delay = (self.initial.as_secs_f64() * doubled).min(self.max.as_secs_f64());
        let sample = if sample.is_nan() {
            0.0
        } else {
            sample.clamp(0.0, 1.0)
        };
        Duration::from_secs_f64(delay * (1.0 - sample * self.jitter))
    }

    /// Whether a connection that was up for `uptime` counts as stable.
    pub fn is_stable(&self, uptime: Duration) -> bool {
        uptime >= self.stable_after
    }
}

/// Keeps a device connected while a Remote uses it. See the [module](self).
#[derive(Debug)]
pub struct Supervisor {
    device: DeviceHandle,
    policy: RetryPolicy,
    release_grace: Duration,
}

impl Supervisor {
    /// A supervisor for the device, with the delays of the [module](self).
    pub fn new(device: &DeviceHandle) -> Self {
        Self {
            device: device.clone(),
            policy: RetryPolicy::default(),
            release_grace: RELEASE_GRACE,
        }
    }

    /// The delay before the second attempt, and the longest delay between attempts. The
    /// default is half a second and 30 seconds. A delay counts from the start of the attempt
    /// that failed. Delays below 50 milliseconds are taken as 50 milliseconds.
    pub fn backoff(mut self, initial: Duration, max: Duration) -> Self {
        self.policy.initial = initial.max(self.policy.min_gap);
        self.policy.max = max.max(self.policy.initial);
        self
    }

    /// How long a connection has to be up for the delays to start over when it ends. The
    /// default is 30 seconds. It keeps a device that drops each connection after a moment
    /// from being tried without a pause. After a stable connection, the next attempt still
    /// waits at least 50 milliseconds.
    pub fn stable_after(mut self, uptime: Duration) -> Self {
        self.policy.stable_after = uptime;
        self
    }

    /// How long the connect function has to return after [`Link::released`], before it is
    /// ended. The default is five seconds. A function that has not called
    /// [`Link::connected`] yet is ended at once: it has no connection to close.
    pub fn release_grace(mut self, grace: Duration) -> Self {
        self.release_grace = grace;
        self
    }

    /// Starts to supervise the device, in a task of its own.
    ///
    /// `connect` is called for each attempt. It connects to the device, calls
    /// [`Link::connected`], and returns when the connection is over: with `Ok` if it closed
    /// the connection or the device did, with an error if the device cannot be reached or
    /// refused the credentials. A function that panics counts as a failed attempt. This needs
    /// unwinding: built with `panic = "abort"`, the driver ends instead.
    ///
    /// The supervisor ends when the device is removed or the driver stops. Dropping the
    /// returned handle does not end it.
    ///
    /// # Panics
    ///
    /// Outside of a Tokio runtime.
    pub fn run<F, Fut>(self, connect: F) -> SupervisorHandle
    where
        F: FnMut(Link) -> Fut + Send + 'static,
        Fut: Future<Output = Result<(), ConnectError>> + Send + 'static,
    {
        // Counts the retries, so that one that comes while an attempt runs is not lost.
        let retry = Arc::new(watch::Sender::new(0_u64));
        let handle = SupervisorHandle {
            retry: retry.clone(),
        };
        tokio::spawn(self.supervise(connect, retry));
        handle
    }

    async fn supervise<F, Fut>(self, mut connect: F, retry: Arc<watch::Sender<u64>>)
    where
        F: FnMut(Link) -> Fut + Send + 'static,
        Fut: Future<Output = Result<(), ConnectError>> + Send + 'static,
    {
        let id = self.device.id().to_owned();
        let mut wanted = self.device.wanted();
        // The supervisor holds the sender too, so this never ends.
        let mut retries = retry.subscribe();
        // The attempts in a row that did not lead to a stable connection.
        let mut failed = 0_u32;
        // What the device is while no attempt runs: disconnected, or unreachable after an
        // attempt that failed.
        let mut settled = DeviceConnection::Disconnected;
        'supervise: loop {
            if wanted.wait_for(true).await.is_err() {
                break;
            }
            // The wakes so far led to this attempt. One that came while the supervisor waited
            // for a Remote, after the delay was over, starts the delays over too.
            if wanted.catch_up() {
                failed = 0;
            }
            let connecting = DeviceConnection::Connecting;
            if self.device.set_connection(connecting).await.is_err() {
                break;
            }
            let link = Link::new(self.device.clone(), wanted.clone());
            let released = link.released.clone();
            let up = link.up.clone();
            // A retry asked for before this attempt is answered by it; one that comes while
            // it runs makes the next attempt at once.
            retries.borrow_and_update();
            let started = Instant::now();
            let mut attempt = Attempt(tokio::spawn(connect(link)));
            let result = tokio::select! {
                result = &mut attempt.0 => Some(result),
                // No Remote uses the device anymore, or the device is gone.
                _ = wanted.wait_for(false) => None,
            };
            let result = match result {
                Some(result) if wanted.get() => result,
                ended => {
                    // A function that never reported the connection up has nothing to close:
                    // it is ended at once, so that a quick wake does not wait for it.
                    if ended.is_none() && up.get().is_some() {
                        released.cancel();
                        let returned = tokio::time::timeout(self.release_grace, &mut attempt.0);
                        if returned.await.is_err() {
                            warn!(
                                device = id,
                                "the connect function did not return after its release"
                            );
                        }
                    }
                    drop(attempt);
                    if up.get().is_some() {
                        settled = DeviceConnection::Disconnected;
                        failed = 0;
                    }
                    // An attempt that was given up says nothing new about the device.
                    let _ = self.device.set_connection(settled).await;
                    continue;
                }
            };

            let unauthorized = match result {
                Ok(Ok(())) => {
                    debug!(device = id, "the connection to the device ended");
                    false
                }
                Ok(Err(ConnectError::Unreachable(reason))) => {
                    info!(device = id, reason, "the device cannot be reached");
                    false
                }
                Ok(Err(ConnectError::Unauthorized(reason))) => {
                    warn!(device = id, reason, "the device refused the credentials");
                    true
                }
                Err(panic) => {
                    error!(device = id, %panic, "the connect function failed");
                    false
                }
            };
            // The delay counts from the start of an attempt that never connected: a connect
            // that took long has waited already. After a connection, from its end.
            let ended = Instant::now();
            let since = if up.get().is_some() { ended } else { started };
            let stable = up
                .get()
                .is_some_and(|up| self.policy.is_stable(up.elapsed()));
            failed = if stable { 0 } else { failed + 1 };
            let delay = match (unauthorized, failed) {
                (true, _) => None,
                (false, 0) => {
                    // Never in a tight loop, also not after a stable connection.
                    tokio::time::sleep_until(ended + self.policy.min_gap).await;
                    continue;
                }
                (false, failed) => Some(self.policy.delay(failed, jitter())),
            };
            settled = DeviceConnection::Unreachable;
            if self.device.set_connection(settled).await.is_err() {
                break;
            }
            let wait = async {
                match delay {
                    Some(delay) => tokio::time::sleep_until(since + delay).await,
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                () = wait => {}
                _ = retries.changed() => failed = 0,
                woken = wanted.woken() => match woken {
                    Ok(()) => failed = 0,
                    Err(_) => break 'supervise,
                },
            }
            // Never in a tight loop, also not after a wake or a retry.
            tokio::time::sleep_until(ended + self.policy.min_gap).await;
        }
        debug!(device = id, "the supervisor of the device ended");
    }
}

/// A connect function that runs. Ended when dropped.
struct Attempt(JoinHandle<Result<(), ConnectError>>);

impl Drop for Attempt {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// A random number in `0.0..1.0`. The standard library seeds each `RandomState` anew.
fn jitter() -> f64 {
    let random = RandomState::new().build_hasher().finish();
    // The upper 53 bits: what a float holds exactly.
    (random >> 11) as f64 / (1_u64 << 53) as f64
}

/// What a running [`Supervisor`] can be asked. Cheap to clone.
#[derive(Debug, Clone)]
pub struct SupervisorHandle {
    retry: Arc<watch::Sender<u64>>,
}

impl SupervisorHandle {
    /// Makes the next attempt at once and starts the delays over. For a driver that has
    /// reason to believe that the device is back, or that got new credentials.
    ///
    /// While the supervisor waits for the next attempt, that attempt is made at once. While
    /// an attempt runs or the device is connected, the attempt after it is made at once, if
    /// it is needed: a driver that gets new credentials while an attempt with the old ones
    /// runs does not wait for the next delay or wake.
    pub fn retry(&self) {
        self.retry
            .send_modify(|retries| *retries = retries.wrapping_add(1));
    }
}

/// What the connect function of a [`Supervisor`] gets for one connection.
#[derive(Debug)]
pub struct Link {
    device: DeviceHandle,
    wanted: watch::Receiver<Use>,
    /// The wakes the function knows about.
    wakes: AtomicU64,
    released: CancellationToken,
    /// Since when the connection is up, as the function reported.
    up: Arc<OnceLock<Instant>>,
}

impl Link {
    fn new(device: DeviceHandle, wanted: Wanted) -> Self {
        let (wanted, seen) = wanted.into_parts();
        Self {
            device,
            wanted,
            wakes: AtomicU64::new(seen.wakes),
            released: CancellationToken::new(),
            up: Arc::default(),
        }
    }

    /// The device.
    pub fn device(&self) -> &DeviceHandle {
        &self.device
    }

    /// Tells that the connection to the device is up: the device is
    /// [connected](DeviceConnection::Connected) from now on.
    pub async fn connected(&self) {
        let _ = self.up.set(Instant::now());
        // An error means that the driver stops, and the function is released.
        let _ = self
            .device
            .set_connection(DeviceConnection::Connected)
            .await;
    }

    /// Waits until the connection is not needed anymore: no Remote uses the device, the
    /// device was removed, or the driver stops. The function should then close the
    /// connection and return. It is ended if it takes longer than the
    /// [grace](Supervisor::release_grace). Before [`connected`](Self::connected), it is
    /// ended at once instead, so this fires only for a connection that is up.
    pub async fn released(&self) {
        self.released.cancelled().await;
    }

    /// Waits until a Remote starts to use the device: it woke up from standby, asked to
    /// connect, or subscribed to the first entity of the device. What that Remote shows may be old,
    /// so it is the moment to read the state of the device again.
    ///
    /// The wake that led to this connection does not count.
    pub async fn woken(&self) {
        let seen = self.wakes.load(Ordering::Relaxed);
        let mut wanted = self.wanted.clone();
        let woken = wanted.wait_for(|device| device.wakes != seen).await;
        match woken.map(|device| device.wakes) {
            Ok(wakes) => self.wakes.store(wakes, Ordering::Relaxed),
            // The device is gone: the release follows.
            Err(_) => std::future::pending().await,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_policy_has_the_numbers_of_the_supervisor() {
        let policy = RetryPolicy::default();
        assert_eq!(policy.initial(), Duration::from_millis(500));
        assert_eq!(policy.max(), Duration::from_secs(30));
        assert_eq!(policy.min_gap(), Duration::from_millis(50));
        assert_eq!(policy.stable_after(), Duration::from_secs(30));
        assert!((policy.jitter() - 0.2).abs() < f64::EPSILON);
        assert!(!policy.is_stable(Duration::from_millis(29_999)));
        assert!(policy.is_stable(Duration::from_secs(30)));
    }

    #[test]
    fn the_delay_doubles_up_to_the_maximum() {
        let policy = RetryPolicy::default();
        let delays: Vec<_> = (1..=8)
            .map(|failed| policy.delay(failed, 0.0).as_millis())
            .collect();
        assert_eq!(delays, [500, 1000, 2000, 4000, 8000, 16000, 30000, 30000]);
        assert_eq!(policy.delay(u32::MAX, 0.0), policy.max());
    }

    #[test]
    fn the_delay_is_shortened_by_up_to_a_fifth() {
        let policy = RetryPolicy::default();
        assert_eq!(policy.delay(1, 0.5), Duration::from_millis(450));
        assert_eq!(policy.delay(1, 1.0), Duration::from_millis(400));
        assert_eq!(policy.delay(1, 7.0), Duration::from_millis(400));
        assert_eq!(policy.delay(9, 1.0), Duration::from_secs(24));
    }

    #[test]
    fn a_sample_out_of_range_is_taken_as_the_nearest_end_and_nan_as_none() {
        let policy = RetryPolicy::default();
        for (sample, millis) in [
            (f64::NAN, 500),
            (-f64::NAN, 500),
            (f64::NEG_INFINITY, 500),
            (-0.5, 500),
            (-0.0, 500),
            (1.5, 400),
            (f64::INFINITY, 400),
            (f64::MAX, 400),
        ] {
            assert_eq!(
                policy.delay(1, sample),
                Duration::from_millis(millis),
                "sample {sample}"
            );
        }
    }

    #[test]
    fn the_jitter_is_a_fraction_that_varies() {
        let values: Vec<_> = (0..16).map(|_| jitter()).collect();
        assert!(values.iter().all(|value| (0.0..1.0).contains(value)));
        assert!(values.iter().any(|value| *value != values[0]));
    }
}
