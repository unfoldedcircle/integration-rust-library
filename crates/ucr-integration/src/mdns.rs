//! Advertising the driver with mDNS, so that Remotes find it on the network.

use std::time::Duration;

use mdns_sd::{ServiceDaemon, ServiceInfo};
use tracing::{debug, info, warn};

use crate::{DriverMetadata, INTEGRATION_API_VERSION};

/// The service type of integration drivers.
const SERVICE_TYPE: &str = "_uc-integration._tcp.local.";
/// How long the withdrawal of the advertisement may take at shutdown.
const WITHDRAW_TIMEOUT: Duration = Duration::from_millis(500);

/// The driver, advertised. Withdraw it when the driver stops.
pub(crate) struct Advertisement {
    daemon: ServiceDaemon,
    fullname: String,
}

/// The TXT record of the service, as the Integration API documents it.
fn txt_record(metadata: &DriverMetadata, token: bool) -> Vec<(&'static str, String)> {
    vec![
        ("name", metadata.name().any().unwrap_or_default().to_owned()),
        (
            "developer",
            metadata.developer_name().unwrap_or_default().to_owned(),
        ),
        ("ver", metadata.version().to_owned()),
        ("ver_api", INTEGRATION_API_VERSION.to_owned()),
        ("pwd", token.to_string()),
    ]
}

/// The host name of the service: the given one, or one made from the driver id.
fn host_name(driver_id: &str, configured: Option<&str>) -> String {
    let name = match configured {
        Some(name) => name.trim_end_matches('.').to_owned(),
        // A host name has letters, digits and hyphens only.
        None => driver_id
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect(),
    };
    if name.ends_with(".local") {
        format!("{name}.")
    } else {
        format!("{name}.local.")
    }
}

/// Advertises the driver on all network interfaces. A failure is logged: the driver works
/// without being found.
pub(crate) fn publish(
    metadata: &DriverMetadata,
    port: u16,
    token: bool,
    hostname: Option<&str>,
) -> Option<Advertisement> {
    let register = || {
        let daemon = ServiceDaemon::new()?;
        let host = host_name(metadata.driver_id(), hostname);
        let txt = txt_record(metadata, token);
        let txt: Vec<(&str, &str)> = txt
            .iter()
            .map(|(key, value)| (*key, value.as_str()))
            .collect();
        // No addresses: the daemon uses the ones of the machine and follows their changes.
        let service = ServiceInfo::new(
            SERVICE_TYPE,
            metadata.driver_id(),
            &host,
            "",
            port,
            &txt[..],
        )?
        .enable_addr_auto();
        let fullname = service.get_fullname().to_owned();
        daemon.register(service)?;
        Ok::<_, mdns_sd::Error>(Advertisement { daemon, fullname })
    };
    match register() {
        Ok(advertisement) => {
            info!(
                service = advertisement.fullname,
                port, "advertising with mDNS"
            );
            Some(advertisement)
        }
        Err(error) => {
            warn!(%error, "cannot advertise the driver with mDNS");
            None
        }
    }
}

impl Advertisement {
    /// Tells the network that the driver is gone and stops the mDNS daemon. Blocks for a
    /// moment.
    pub(crate) fn withdraw(self) {
        // Errors mean the daemon is gone already.
        if let Ok(done) = self.daemon.unregister(&self.fullname) {
            let _ = done.recv_timeout(WITHDRAW_TIMEOUT);
        }
        if let Ok(done) = self.daemon.shutdown() {
            let _ = done.recv_timeout(WITHDRAW_TIMEOUT);
        }
        debug!(service = self.fullname, "mDNS advertisement withdrawn");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Developer, Text};

    #[test]
    fn the_txt_record_describes_the_driver() {
        let metadata = DriverMetadata::new(
            "my-driver",
            Text::en("My driver").with("de", "Mein Treiber"),
            "1.2.3",
        )
        .unwrap()
        .with_developer(Developer::named("Foobar Inc"));
        assert_eq!(
            txt_record(&metadata, true),
            [
                ("name", "My driver".to_owned()),
                ("developer", "Foobar Inc".to_owned()),
                ("ver", "1.2.3".to_owned()),
                ("ver_api", INTEGRATION_API_VERSION.to_owned()),
                ("pwd", "true".to_owned()),
            ]
        );

        let metadata = DriverMetadata::new("my-driver", "My driver", "1.2.3").unwrap();
        let record = txt_record(&metadata, false);
        assert_eq!(record[1], ("developer", String::new()));
        assert_eq!(record[4], ("pwd", "false".to_owned()));
    }

    #[test]
    fn host_names() {
        assert_eq!(host_name("my-driver", None), "my-driver.local.");
        assert_eq!(host_name("my_driver.v2", None), "my-driver-v2.local.");
        assert_eq!(host_name("my-driver", Some("remote")), "remote.local.");
        assert_eq!(
            host_name("my-driver", Some("remote.local")),
            "remote.local."
        );
        assert_eq!(
            host_name("my-driver", Some("remote.local.")),
            "remote.local."
        );
    }

    #[test]
    fn the_service_is_named_after_the_driver() {
        let host = host_name("my-driver", None);
        let service = ServiceInfo::new(
            SERVICE_TYPE,
            "my-driver",
            &host,
            "",
            9090,
            &[("ver", "1.2.3")][..],
        )
        .unwrap();
        assert_eq!(
            service.get_fullname(),
            "my-driver._uc-integration._tcp.local."
        );
        assert_eq!(service.get_port(), 9090);
        assert_eq!(service.get_property_val_str("ver"), Some("1.2.3"));
    }
}
