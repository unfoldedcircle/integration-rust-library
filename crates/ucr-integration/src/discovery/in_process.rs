//! Discovery with mDNS spoken by the driver itself.

use mdns_sd::{ResolvedService, ServiceDaemon, ServiceEvent};
use tracing::debug;

use super::{DiscoveryError, MdnsEvents, MdnsProvider, MdnsService};

/// Discovers by speaking mDNS in the process of the driver, with the `mdns-sd` crate. It
/// needs no service of the machine, and is what the library uses where `avahi-browse` does
/// not work.
///
/// Each browser has its own mDNS sockets for as long as it lives.
#[derive(Debug, Clone, Default)]
pub struct InProcessMdns {}

impl InProcessMdns {
    /// The provider.
    pub fn new() -> Self {
        Self::default()
    }
}

impl MdnsProvider for InProcessMdns {
    fn browse(&self, service_type: &str, events: MdnsEvents) -> Result<(), DiscoveryError> {
        let unavailable = |error: mdns_sd::Error| DiscoveryError::Unavailable(error.to_string());
        // A daemon per browser: browsers for the same service type would share one listener
        // in a common daemon.
        let daemon = ServiceDaemon::new().map_err(unavailable)?;
        let domain = format!("{service_type}.local.");
        let found = daemon.browse(&domain).map_err(unavailable)?;
        let service_type = service_type.to_owned();
        tokio::spawn(async move {
            let failure = loop {
                let event = tokio::select! {
                    () = events.closed() => break None,
                    event = found.recv_async() => event,
                };
                let listening = match event {
                    Ok(ServiceEvent::ServiceResolved(resolved)) => {
                        events
                            .found(service(&resolved, &service_type, &domain))
                            .await
                    }
                    Ok(ServiceEvent::ServiceRemoved(_, fullname)) => {
                        events.lost(instance_name(&fullname, &domain)).await
                    }
                    Ok(_) => true,
                    Err(error) => break Some(DiscoveryError::Failed(error.to_string())),
                };
                if !listening {
                    break None;
                }
            };
            // An error means the daemon is gone already.
            if let Ok(done) = daemon.shutdown() {
                let _ = done.recv_async().await;
            }
            debug!(service_type, "mDNS browser stopped");
            if let Some(failure) = failure {
                events.failed(failure).await;
            }
        });
        Ok(())
    }
}

/// The instance name in a full service name such as `Living room._hue._tcp.local.`.
fn instance_name(fullname: &str, domain: &str) -> String {
    let name = fullname.strip_suffix(domain).unwrap_or(fullname);
    name.trim_end_matches('.').to_owned()
}

fn service(resolved: &ResolvedService, service_type: &str, domain: &str) -> MdnsService {
    let name = instance_name(&resolved.fullname, domain);
    let hostname = resolved.host.trim_end_matches('.');
    let mut service = MdnsService::new(name, service_type).with_host(hostname, resolved.port);
    for property in resolved.txt_properties.iter() {
        service = service.with_property(property.key(), property.val_str());
    }
    // In a stable order, so that a service that has not changed compares equal.
    let mut addresses: Vec<_> = resolved
        .addresses
        .iter()
        .map(|ip| ip.to_ip_addr())
        .collect();
    addresses.sort();
    addresses
        .into_iter()
        .fold(service, MdnsService::with_address)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_instance_name_is_the_start_of_the_full_name() {
        let domain = "_hue._tcp.local.";
        assert_eq!(
            instance_name("Living room._hue._tcp.local.", domain),
            "Living room"
        );
        assert_eq!(instance_name("a.b._hue._tcp.local.", domain), "a.b");
        assert_eq!(instance_name("other", domain), "other");
    }
}
