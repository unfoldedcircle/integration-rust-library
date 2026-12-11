# Design

## Context

Current State Analysis, measured at commit `9f78340` (`docs/archive-tls-and-ui-changes`):

- The library has no discovery. Its only mDNS code advertises the driver with the `mdns-sd`
  crate (`src/mdns.rs:77`), switched with `IntegrationBuilder::mdns` (`src/integration.rs:334`).
- A setup flow gets a `SetupContext` (`src/setup/mod.rs:123`) with no way to reach an
  `IntegrationHandle`: the flow is given to the builder before `bind` creates the handle.
- 357 tests with the default features.

Constraints given by the maintainers: discovery must not rely on a Rust crate alone; the
Remote is planned to provide discovery through the Integration API; on Linux and on the Remote
the native avahi must be usable; D-Bus is probably not reachable in the sandbox of the Remote,
so the `avahi-browse` tool comes first. Home Assistant's discovery was to be looked at for
concepts that driver developers may know.

## Goals / Non-Goals

**Goals:** one interface for a driver whoever discovers; avahi through its tool; a fallback
that needs no configuration; room for the Remote as a provider and for other protocols.

**Non-Goals:** SSDP, DHCP and other protocols; a provider for the advertisement; a D-Bus
client; starting a setup from a discovery.

## Decisions

### What is taken from Home Assistant, and what is not

| Home Assistant | Here | Why |
|---|---|---|
| Matchers per protocol in the manifest: a `zeroconf` type with lowercase wildcard filters on `name` and `properties` | `MdnsQuery::new(type).name(pattern).property(key, pattern)`, case ignored, `*` and `?` | Taken. A declarative matcher can be handed to whoever discovers, which is what a Remote that discovers for the driver needs. In code and not in `driver.json`: the Integration API has no field for it yet. |
| A service info object per protocol (`ZeroconfServiceInfo`) | `MdnsService` with `name`, `service_type`, `hostname`, `port`, `addresses`, `properties`, `ip_address()` | Taken, with the same vocabulary. Another protocol gets its own query and info type, as there. |
| One shared mDNS instance; "never start your own" | Discovery comes from the integration (`handle.discovery()`), the provider is set once on the builder | Taken. It is also what lets the Remote become the provider later. |
| A registered callback with a matcher, cancelled by the returned function | `Discovery::browse` returns an `MdnsBrowser`; `next().await` gives the events, dropping it cancels | The concept is taken, the form is not: a registered callback needs shared state and cannot wait. A value that is awaited and dropped is the idiom of this library (`VoiceSession`, `Wanted`). |
| Unique id, and updating the stored host when a known device is discovered again | The browser reports a changed service again; the module documentation says to identify a device by a property or its name | The concept is taken as guidance. The library has no registry of configured devices to update. |
| A discovery starts a config flow (`async_step_zeroconf`) | Not taken | A Remote starts a setup, a driver cannot. A setup flow calls `find` instead. |
| Lookups in a cache (`async_get_discovery_info_by_st`) | `Discovery::find(query, wait)` | Without a discovery that always runs there is no cache; `find` browses for a given time. |

### Public API (`ucr_integration::discovery`, additive)

```rust
pub struct MdnsQuery;      // new(service_type) .name(pattern) .property(key, pattern)
#[non_exhaustive] pub struct MdnsService { pub name, pub service_type, pub hostname, pub port,
                                           pub addresses: Vec<IpAddr>, pub properties: BTreeMap<String, String> }
#[non_exhaustive] pub enum MdnsEvent { Found(MdnsService), Lost { name: String } }
pub struct Discovery;      // Clone
impl Discovery {
    pub fn browse(&self, query: MdnsQuery) -> MdnsBrowser;
    pub async fn find(&self, query: MdnsQuery, wait: Duration) -> Result<Vec<MdnsService>, DiscoveryError>;
}
impl MdnsBrowser { pub async fn next(&mut self) -> Result<MdnsEvent, DiscoveryError>; }
#[non_exhaustive] pub enum DiscoveryError { Unavailable(String), Failed(String), Ended }

pub trait MdnsProvider: Send + Sync + 'static {
    fn browse(&self, service_type: &str, events: MdnsEvents) -> Result<(), DiscoveryError>;
}
impl MdnsEvents { async fn found(&self, MdnsService) -> bool; async fn lost(&self, name) -> bool;
                  async fn failed(self, DiscoveryError); async fn closed(&self); }
pub struct AvahiBrowse;    // new(), with_program(path)
pub struct InProcessMdns;  // feature `mdns`

impl IntegrationBuilder { pub fn mdns_discovery(self, provider: impl MdnsProvider) -> Self; }
impl IntegrationHandle  { pub fn discovery(&self) -> Discovery; }
impl SetupContext       { pub fn discovery(&self) -> Discovery; }
```

```rust
let bridges = MdnsQuery::new("_hue._tcp").property("modelid", "bsb*");
let found = ctx.discovery().find(bridges, Duration::from_secs(3)).await?;
```

- **The provider only browses a service type; the library applies the patterns.** A provider
  stays a few lines, and all providers match alike.
- **The provider trait is synchronous and reports through `MdnsEvents`.** It can be used as a
  trait object, and a provider runs its own task for as long as somebody listens.
- **Fallback rule.** Providers are tried in order. The next one is used when one cannot start
  or fails before it has reported anything. One that has reported is not replaced, because the
  next would report the same services again.
- **`avahi-browse --parsable --resolve --no-db-lookup <type>`**, one process per browser,
  ended when the browser is dropped. The tool reports a service once per interface and IP
  version; the library merges them into one service with all addresses and reports it as gone
  when the last is gone.
- **`InProcessMdns` uses one `mdns-sd` daemon per browser.** Two browsers for the same service
  type would share one listener in a common daemon.
- **`SetupContext::discovery`** because a flow cannot reach the handle (see the analysis).
- **The advertisement stays as it is.** Its public interface is the switch
  `IntegrationBuilder::mdns`; a setter for another advertiser can be added next to it without
  a breaking change (ADR 0008).

Bounds: 32 events wait per browser and 32 behind a provider; a provider waits when they are
full. After `avahi-browse` has ended, its last output is waited for 200 milliseconds.

## Risks / Trade-offs

Failure Mode Analysis:

- [`avahi-browse` is not installed] → the provider reports `Unavailable`, the next is used.
- [`avahi-browse` cannot reach the daemon] → it ends at once; the next provider is used and
  the tool's message is logged at debug level. **The tool talks to the daemon over D-Bus
  itself**, so where D-Bus is blocked for the driver it fails in this way. Whether it works in
  the sandbox of the Remote has to be tried on a device.
- [`avahi-browse` ends later, for example because the daemon is restarted] → the browser
  reports `Failed` and ends; the driver browses again.
- [Another process holds the output of the tool open] → the provider watches for the end of
  the tool and not only for the end of its output.
- [The format of the tool's output changes or a line is damaged] → lines that are not
  understood are ignored; a service with an address that cannot be read is reported without it.
- [A driver does not read its browser] → the queues fill and the provider waits; with
  `avahi-browse` the tool blocks on its output.
- [No provider works, as in a build without the `mdns` feature on a machine without avahi] →
  `DiscoveryError::Unavailable`; a setup flow can still ask for an address.
- [Discovery in the process next to an avahi daemon] → both listen on the mDNS port, which
  works but is what the order of the providers avoids.

## Migration Plan

Nothing to migrate. Verification target: unit tests for patterns, the parser and the fallback
with a scripted provider; end-to-end tests with fixtures that stand in for `avahi-browse`
(found services, the tool ended with the browser, a tool that fails, a tool that is missing, a
setup flow); two tests in a real network, ignored by default. Unix for the fixtures.

## Open Questions

- Does `avahi-browse` work in the sandbox of the Remote? Not blocking: the fallback covers a
  failure. To be tried on a device.
