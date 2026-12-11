//! Finding the devices of a driver in the local network.
//!
//! A driver says what it looks for with an [`MdnsQuery`] and gets what is found, either once
//! for a setup flow or as it comes and goes while the driver runs:
//!
//! ```no_run
//! use std::time::Duration;
//! use ucr_integration::discovery::{DiscoveryError, MdnsEvent, MdnsQuery};
//!
//! # async fn example(handle: ucr_integration::IntegrationHandle) -> Result<(), DiscoveryError> {
//! let discovery = handle.discovery();
//!
//! // In a setup flow: what is there right now.
//! let bridges = MdnsQuery::new("_hue._tcp").property("modelid", "bsb*");
//! for bridge in discovery.find(bridges.clone(), Duration::from_secs(3)).await? {
//!     println!("{} at {:?}", bridge.name, bridge.ip_address());
//! }
//!
//! // While the driver runs: follow a device whose address may change.
//! let mut browser = discovery.browse(bridges);
//! loop {
//!     match browser.next().await? {
//!         MdnsEvent::Found(bridge) => println!("{} is at {:?}", bridge.name, bridge.ip_address()),
//!         MdnsEvent::Lost { name } => println!("{name} is gone"),
//!         _ => {}
//!     }
//! }
//! # }
//! ```
//!
//! Identify a device by something that does not change, a serial number in its properties or
//! its instance name, and not by its address or host name: those are what discovery is for
//! when they change.
//!
//! # Who does the discovery
//!
//! The library does not tie discovery to one implementation. An [`MdnsProvider`] does the
//! work, and the driver uses the same interface whichever it is:
//!
//! - [`AvahiBrowse`] asks the avahi daemon of the machine through the `avahi-browse` tool. It
//!   is tried first: where avahi runs, as on the Remote and on most Linux systems, it already
//!   listens to the network.
//! - `InProcessMdns` (feature `mdns`) speaks mDNS itself. It is used where `avahi-browse`
//!   cannot be run or fails before it reports anything.
//! - A driver can set its own with
//!   [`IntegrationBuilder::mdns_discovery`](crate::IntegrationBuilder::mdns_discovery).

mod avahi;
#[cfg(feature = "mdns")]
mod in_process;

use std::collections::{BTreeMap, HashSet};
use std::fmt;
use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::mpsc;
use tracing::debug;

pub use self::avahi::AvahiBrowse;
#[cfg(feature = "mdns")]
pub use self::in_process::InProcessMdns;

/// How many events wait for a driver, and for the library behind a provider. A provider waits
/// when they are full.
const EVENT_QUEUE: usize = 32;

/// Why a discovery did not work.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum DiscoveryError {
    /// No provider can discover on this machine. The text says why the last one could not.
    #[error("discovery is not available: {0}")]
    Unavailable(String),
    /// The provider failed while it was discovering. The text names the problem.
    #[error("discovery failed: {0}")]
    Failed(String),
    /// The discovery has ended, because it failed before or the driver is stopping.
    #[error("the discovery has ended")]
    Ended,
}

/// What a driver looks for with mDNS: a service type, and optionally patterns that the name
/// and the properties of a service have to match.
///
/// Patterns are compared without regard to case and may contain `*` for any text and `?` for
/// one character, as the mDNS matchers of Home Assistant do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MdnsQuery {
    service_type: String,
    name: Option<String>,
    properties: Vec<(String, String)>,
}

impl MdnsQuery {
    /// A query for a service type, for example `_hue._tcp`. A domain, as in
    /// `_hue._tcp.local.`, is accepted and ignored: discovery is in the local network.
    pub fn new(service_type: impl AsRef<str>) -> Self {
        let service_type = service_type.as_ref().trim_end_matches('.');
        let service_type = service_type.strip_suffix(".local").unwrap_or(service_type);
        Self {
            service_type: service_type.to_owned(),
            name: None,
            properties: Vec::new(),
        }
    }

    /// Only services whose instance name matches the pattern, for example `Philips Hue*`.
    #[must_use]
    pub fn name(mut self, pattern: impl Into<String>) -> Self {
        self.name = Some(pattern.into());
        self
    }

    /// Only services that have the property and whose value matches the pattern. Several
    /// properties must all match.
    #[must_use]
    pub fn property(mut self, key: impl Into<String>, pattern: impl Into<String>) -> Self {
        self.properties.push((key.into(), pattern.into()));
        self
    }

    /// The service type without a domain, for example `_hue._tcp`.
    pub fn service_type(&self) -> &str {
        &self.service_type
    }

    fn matches(&self, service: &MdnsService) -> bool {
        let name = self.name.as_deref();
        name.is_none_or(|pattern| glob(pattern, &service.name))
            && self.properties.iter().all(|(key, pattern)| {
                let value = service.property(key);
                value.is_some_and(|value| glob(pattern, value))
            })
    }
}

/// Whether `text` matches `pattern`, in which `*` stands for any text and `?` for one
/// character. Case is ignored.
fn glob(pattern: &str, text: &str) -> bool {
    let pattern: Vec<char> = pattern.to_lowercase().chars().collect();
    let text: Vec<char> = text.to_lowercase().chars().collect();
    let (mut p, mut t) = (0, 0);
    // Where the last `*` is, and how much text it has taken so far.
    let mut star: Option<(usize, usize)> = None;
    while t < text.len() {
        if p < pattern.len() && (pattern[p] == '?' || pattern[p] == text[t]) {
            p += 1;
            t += 1;
        } else if p < pattern.len() && pattern[p] == '*' {
            star = Some((p, t));
            p += 1;
        } else if let Some((star_p, star_t)) = star {
            // Let the last `*` take one more character and try again.
            p = star_p + 1;
            t = star_t + 1;
            star = Some((star_p, star_t + 1));
        } else {
            return false;
        }
    }
    pattern[p..].iter().all(|c| *c == '*')
}

/// A service that was found with mDNS.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct MdnsService {
    /// The instance name of the service, for example `Living room`. It identifies the
    /// service among those of its type.
    pub name: String,
    /// The service type without a domain, for example `_hue._tcp`.
    pub service_type: String,
    /// The host name of the device, for example `hue-bridge.local`.
    pub hostname: String,
    /// The port of the service.
    pub port: u16,
    /// The addresses of the device, as far as they are known.
    pub addresses: Vec<IpAddr>,
    /// The properties of the TXT record of the service.
    pub properties: BTreeMap<String, String>,
}

impl MdnsService {
    /// A service without host, addresses and properties, for a provider to fill in.
    pub fn new(name: impl Into<String>, service_type: impl AsRef<str>) -> Self {
        Self {
            name: name.into(),
            service_type: MdnsQuery::new(service_type).service_type,
            hostname: String::new(),
            port: 0,
            addresses: Vec::new(),
            properties: BTreeMap::new(),
        }
    }

    /// Sets the host name and the port.
    #[must_use]
    pub fn with_host(mut self, hostname: impl Into<String>, port: u16) -> Self {
        self.hostname = hostname.into();
        self.port = port;
        self
    }

    /// Adds an address, unless the service has it already.
    #[must_use]
    pub fn with_address(mut self, address: IpAddr) -> Self {
        if !self.addresses.contains(&address) {
            self.addresses.push(address);
        }
        self
    }

    /// Sets a property.
    #[must_use]
    pub fn with_property(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.properties.insert(key.into(), value.into());
        self
    }

    /// The address to connect to: the first IPv4 address, or else the first address.
    pub fn ip_address(&self) -> Option<IpAddr> {
        let v4 = self.addresses.iter().find(|address| address.is_ipv4());
        v4.or(self.addresses.first()).copied()
    }

    /// The value of a property. The key is compared without regard to case.
    pub fn property(&self, key: &str) -> Option<&str> {
        let property = self
            .properties
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key));
        property.map(|(_, value)| value.as_str())
    }
}

/// What a browser reports.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum MdnsEvent {
    /// A service was found, or a service that was found before has changed, for example its
    /// address.
    Found(MdnsService),
    /// A service that was found before is gone, or does not match the query anymore.
    Lost {
        /// The instance name of the service.
        name: String,
    },
}

/// Does mDNS discovery for the library. See the [module documentation](self).
///
/// An implementation browses for one service type and reports every service of that type;
/// the library applies the name and property patterns of the query.
pub trait MdnsProvider: Send + Sync + 'static {
    /// Starts to browse for `service_type`, which has no domain (`_hue._tcp`), and reports to
    /// `events` from a task of its own until [`MdnsEvents::closed`] completes. Called in a
    /// Tokio runtime.
    ///
    /// # Errors
    ///
    /// [`DiscoveryError::Unavailable`] if the provider cannot work on this machine. The
    /// library then tries the next provider. A failure that shows later is reported with
    /// [`MdnsEvents::failed`].
    fn browse(&self, service_type: &str, events: MdnsEvents) -> Result<(), DiscoveryError>;
}

/// Where an [`MdnsProvider`] reports what it finds.
#[derive(Debug)]
pub struct MdnsEvents {
    tx: mpsc::Sender<Reported>,
}

#[derive(Debug)]
enum Reported {
    Found(MdnsService),
    Lost(String),
    Failed(DiscoveryError),
}

impl MdnsEvents {
    /// Reports a service that was found, or that has changed. Returns `false` if nobody
    /// listens anymore, so that the provider can stop.
    pub async fn found(&self, service: MdnsService) -> bool {
        self.tx.send(Reported::Found(service)).await.is_ok()
    }

    /// Reports that the service with this instance name is gone. Returns `false` if nobody
    /// listens anymore.
    pub async fn lost(&self, name: impl Into<String>) -> bool {
        self.tx.send(Reported::Lost(name.into())).await.is_ok()
    }

    /// Reports that the provider cannot go on, and ends the reporting.
    pub async fn failed(self, error: DiscoveryError) {
        let _ = self.tx.send(Reported::Failed(error)).await;
    }

    /// Completes when nobody listens anymore.
    pub async fn closed(&self) {
        self.tx.closed().await;
    }
}

/// Discovery for a driver. Get it from
/// [`IntegrationHandle::discovery`](crate::IntegrationHandle::discovery) or, in a setup flow,
/// from [`SetupContext::discovery`](crate::setup::SetupContext::discovery). See the
/// [module documentation](self).
#[derive(Clone)]
pub struct Discovery {
    /// Tried in order until one works.
    providers: Arc<[Arc<dyn MdnsProvider>]>,
}

impl Discovery {
    pub(crate) fn new(providers: Vec<Arc<dyn MdnsProvider>>) -> Self {
        Self {
            providers: providers.into(),
        }
    }

    /// The providers of the library: `avahi-browse`, then mDNS in the process.
    pub(crate) fn standard() -> Self {
        Self::new(vec![
            Arc::new(AvahiBrowse::new()),
            #[cfg(feature = "mdns")]
            Arc::new(InProcessMdns::new()),
        ])
    }

    /// Starts to look for the services of a query and follows them until the browser is
    /// dropped. Services that are there already are reported first.
    pub fn browse(&self, query: MdnsQuery) -> MdnsBrowser {
        let (events, rx) = mpsc::channel(EVENT_QUEUE);
        tokio::spawn(browse(self.providers.clone(), query, events));
        MdnsBrowser { rx }
    }

    /// Looks for the services of a query for the time given and returns what was found,
    /// sorted by name. A few seconds are usually enough for the devices to answer.
    ///
    /// # Errors
    ///
    /// [`DiscoveryError`] if discovery is not available or failed.
    pub async fn find(
        &self,
        query: MdnsQuery,
        wait: Duration,
    ) -> Result<Vec<MdnsService>, DiscoveryError> {
        let mut browser = self.browse(query);
        let mut found = BTreeMap::new();
        let collect = async {
            loop {
                match browser.next().await? {
                    MdnsEvent::Found(service) => found.insert(service.name.clone(), service),
                    MdnsEvent::Lost { name } => found.remove(&name),
                };
            }
        };
        match tokio::time::timeout(wait, collect).await {
            Ok(Err::<(), _>(error)) => Err(error),
            // The time is up.
            _ => Ok(found.into_values().collect()),
        }
    }
}

impl fmt::Debug for Discovery {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Discovery")
            .field("providers", &self.providers.len())
            .finish()
    }
}

/// The services of a query as they come and go. Created by [`Discovery::browse`]; dropping it
/// ends the discovery.
#[derive(Debug)]
pub struct MdnsBrowser {
    rx: mpsc::Receiver<Result<MdnsEvent, DiscoveryError>>,
}

impl MdnsBrowser {
    /// Waits for the next event.
    ///
    /// # Errors
    ///
    /// [`DiscoveryError::Unavailable`] or [`DiscoveryError::Failed`] once, when the discovery
    /// stops working, and [`DiscoveryError::Ended`] from then on.
    pub async fn next(&mut self) -> Result<MdnsEvent, DiscoveryError> {
        self.rx.recv().await.unwrap_or(Err(DiscoveryError::Ended))
    }
}

/// Runs a query with the first provider that works and forwards what matches.
async fn browse(
    providers: Arc<[Arc<dyn MdnsProvider>]>,
    query: MdnsQuery,
    out: mpsc::Sender<Result<MdnsEvent, DiscoveryError>>,
) {
    let mut failure = DiscoveryError::Unavailable("no provider is configured".into());
    for provider in providers.iter() {
        let (tx, mut reports) = mpsc::channel(EVENT_QUEUE);
        if let Err(error) = provider.browse(&query.service_type, MdnsEvents { tx }) {
            debug!(%error, "discovery provider cannot be used");
            failure = error;
            continue;
        }
        // Whether the provider has reported anything, and the services the driver knows.
        let mut worked = false;
        let mut known = HashSet::new();
        failure = loop {
            let report = tokio::select! {
                // Dropping `reports` on return tells the provider to stop.
                () = out.closed() => return,
                report = reports.recv() => report,
            };
            let event = match report {
                Some(Reported::Found(service)) if query.matches(&service) => {
                    known.insert(service.name.clone());
                    MdnsEvent::Found(service)
                }
                // A service that has changed so that it does not match anymore.
                Some(Reported::Found(MdnsService { name, .. })) | Some(Reported::Lost(name)) => {
                    worked = true;
                    if !known.remove(&name) {
                        continue;
                    }
                    MdnsEvent::Lost { name }
                }
                Some(Reported::Failed(error)) => break error,
                None => break DiscoveryError::Failed("the provider stopped".into()),
            };
            worked = true;
            if out.send(Ok(event)).await.is_err() {
                return;
            }
        };
        if worked {
            // The driver has seen services of this provider; another one would report them
            // again. The driver decides whether to start over.
            break;
        }
        debug!(error = %failure, "discovery provider failed, trying the next");
    }
    let _ = out.send(Err(failure)).await;
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    /// A provider that reports what a test tells it to.
    #[derive(Default)]
    struct Scripted {
        /// What `browse` answers, if not with success.
        unavailable: Option<DiscoveryError>,
        script: Mutex<Option<mpsc::UnboundedReceiver<Reported>>>,
        browsed: Mutex<Vec<String>>,
    }

    impl Scripted {
        fn new() -> (Arc<Self>, mpsc::UnboundedSender<Reported>) {
            let (tx, rx) = mpsc::unbounded_channel();
            let provider = Self {
                script: Mutex::new(Some(rx)),
                ..Self::default()
            };
            (Arc::new(provider), tx)
        }

        fn unavailable(reason: &str) -> Arc<Self> {
            Arc::new(Self {
                unavailable: Some(DiscoveryError::Unavailable(reason.into())),
                ..Self::default()
            })
        }
    }

    impl MdnsProvider for Scripted {
        fn browse(&self, service_type: &str, events: MdnsEvents) -> Result<(), DiscoveryError> {
            self.browsed.lock().unwrap().push(service_type.to_owned());
            if let Some(error) = &self.unavailable {
                return Err(error.clone());
            }
            let mut script = self.script.lock().unwrap().take().expect("browsed once");
            tokio::spawn(async move {
                loop {
                    tokio::select! {
                        () = events.closed() => return,
                        report = script.recv() => match report {
                            Some(Reported::Failed(error)) => return events.failed(error).await,
                            Some(report) => { let _ = events.tx.send(report).await; }
                            None => return,
                        },
                    }
                }
            });
            Ok(())
        }
    }

    fn bridge(name: &str, model: &str) -> MdnsService {
        MdnsService::new(name, "_hue._tcp.local.")
            .with_host("bridge.local", 443)
            .with_address("fe80::1".parse().unwrap())
            .with_address("192.168.1.20".parse().unwrap())
            .with_property("modelid", model)
    }

    fn discovery(providers: Vec<Arc<Scripted>>) -> Discovery {
        let providers = providers.into_iter().map(|p| p as Arc<dyn MdnsProvider>);
        Discovery::new(providers.collect())
    }

    #[test]
    fn patterns() {
        for (pattern, text, matches) in [
            ("bsb*", "BSB002", true),
            ("BSB*", "bsb002", true),
            ("*", "", true),
            ("", "", true),
            ("", "a", false),
            ("b?b002", "bsb002", true),
            ("b?b", "bsb002", false),
            ("*002", "bsb002", true),
            ("*00*2", "bsb002", true),
            ("*a*b*", "xxaxxbxx", true),
            ("*a*b", "xxaxxbxx", false),
            ("philips hue*", "Philips Hue - 1A2B3C", true),
            ("ä*", "Äpfel", true),
        ] {
            assert_eq!(glob(pattern, text), matches, "{pattern} / {text}");
        }
    }

    #[test]
    fn a_query_and_a_service_have_no_domain() {
        assert_eq!(
            MdnsQuery::new("_hue._tcp.local.").service_type(),
            "_hue._tcp"
        );
        assert_eq!(MdnsQuery::new("_hue._tcp.").service_type(), "_hue._tcp");
        assert_eq!(MdnsQuery::new("_hue._tcp").service_type(), "_hue._tcp");
        let service = bridge("Bridge", "BSB002");
        assert_eq!(service.service_type, "_hue._tcp");
        assert_eq!(service.ip_address(), Some("192.168.1.20".parse().unwrap()));
        assert_eq!(service.property("ModelId"), Some("BSB002"));
        assert_eq!(MdnsService::new("x", "_a._tcp").ip_address(), None);
    }

    #[tokio::test]
    async fn a_browser_reports_what_matches_the_query() {
        let (provider, script) = Scripted::new();
        let discovery = discovery(vec![provider.clone()]);
        let query = MdnsQuery::new("_hue._tcp.local.")
            .name("bridge*")
            .property("modelid", "bsb*");
        let mut browser = discovery.browse(query);

        script
            .send(Reported::Found(bridge("Lamp", "BSB002")))
            .unwrap();
        script
            .send(Reported::Found(bridge("Bridge 1", "LCT")))
            .unwrap();
        script.send(Reported::Lost("Lamp".into())).unwrap();
        script
            .send(Reported::Found(bridge("Bridge 2", "BSB002")))
            .unwrap();
        assert_eq!(
            browser.next().await,
            Ok(MdnsEvent::Found(bridge("Bridge 2", "BSB002")))
        );

        // A change that still matches is reported, one that does not is a loss.
        let moved = bridge("Bridge 2", "BSB002").with_address("192.168.1.21".parse().unwrap());
        script.send(Reported::Found(moved.clone())).unwrap();
        assert_eq!(browser.next().await, Ok(MdnsEvent::Found(moved)));
        script
            .send(Reported::Found(bridge("Bridge 2", "LCT")))
            .unwrap();
        let lost = MdnsEvent::Lost {
            name: "Bridge 2".into(),
        };
        assert_eq!(browser.next().await, Ok(lost));
        // It is lost once.
        script.send(Reported::Lost("Bridge 2".into())).unwrap();
        script
            .send(Reported::Found(bridge("Bridge 3", "BSB002")))
            .unwrap();
        assert_eq!(
            browser.next().await,
            Ok(MdnsEvent::Found(bridge("Bridge 3", "BSB002")))
        );

        assert_eq!(*provider.browsed.lock().unwrap(), ["_hue._tcp"]);
    }

    #[tokio::test]
    async fn dropping_the_browser_stops_the_provider() {
        let (provider, script) = Scripted::new();
        let browser = discovery(vec![provider]).browse(MdnsQuery::new("_hue._tcp"));
        drop(browser);
        // The provider's task ends and drops its end of the script.
        tokio::time::timeout(Duration::from_secs(5), script.closed())
            .await
            .expect("the provider is told to stop");
    }

    #[tokio::test]
    async fn the_next_provider_is_used_when_one_cannot_work() {
        let (failing, fail) = Scripted::new();
        let (working, script) = Scripted::new();
        let providers = vec![Scripted::unavailable("no avahi"), failing, working];
        let mut browser = discovery(providers).browse(MdnsQuery::new("_hue._tcp"));

        fail.send(Reported::Failed(DiscoveryError::Failed(
            "daemon not running".into(),
        )))
        .unwrap();
        script
            .send(Reported::Found(bridge("Bridge", "BSB002")))
            .unwrap();
        assert_eq!(
            browser.next().await,
            Ok(MdnsEvent::Found(bridge("Bridge", "BSB002")))
        );

        // A provider that has worked is not replaced: its failure is reported.
        let failure = DiscoveryError::Failed("network down".into());
        script.send(Reported::Failed(failure.clone())).unwrap();
        assert_eq!(browser.next().await, Err(failure));
        assert_eq!(browser.next().await, Err(DiscoveryError::Ended));
    }

    #[tokio::test]
    async fn without_a_working_provider_discovery_is_unavailable() {
        let none = Discovery::new(Vec::new());
        let error = none
            .find(MdnsQuery::new("_hue._tcp"), Duration::from_secs(5))
            .await;
        assert!(matches!(error, Err(DiscoveryError::Unavailable(_))));

        let providers = vec![
            Scripted::unavailable("no avahi"),
            Scripted::unavailable("no socket"),
        ];
        let mut browser = discovery(providers).browse(MdnsQuery::new("_hue._tcp"));
        let unavailable = DiscoveryError::Unavailable("no socket".into());
        assert_eq!(browser.next().await, Err(unavailable));
    }

    #[tokio::test(start_paused = true)]
    async fn find_returns_what_was_found_in_the_time_given() {
        let (provider, script) = Scripted::new();
        let discovery = discovery(vec![provider]);
        script.send(Reported::Found(bridge("B", "BSB002"))).unwrap();
        script
            .send(Reported::Found(bridge("Gone", "BSB002")))
            .unwrap();
        script.send(Reported::Found(bridge("A", "BSB002"))).unwrap();
        script.send(Reported::Lost("Gone".into())).unwrap();

        let found = discovery
            .find(MdnsQuery::new("_hue._tcp"), Duration::from_secs(3))
            .await;
        let names: Vec<String> = found.unwrap().into_iter().map(|s| s.name).collect();
        assert_eq!(names, ["A", "B"]);
    }
}
