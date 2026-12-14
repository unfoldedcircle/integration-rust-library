//! The error type of the library.

use std::net::SocketAddr;

/// An error of the library.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// The driver could not listen on its address, for example because it is in use.
    #[error("cannot listen on {addr}: {source}")]
    Bind {
        /// The address that could not be bound.
        addr: SocketAddr,
        /// The error of the operating system.
        #[source]
        source: std::io::Error,
    },
    /// An environment variable that configures the driver has a value that cannot be used.
    #[error("invalid value of the environment variable {name}: {value}")]
    InvalidEnvironment {
        /// The name of the variable.
        name: &'static str,
        /// Its value.
        value: String,
    },
    /// A setting of the [`IntegrationBuilder`](crate::IntegrationBuilder) cannot be used. The
    /// text names the problem.
    #[error("invalid setting: {0}")]
    InvalidSetting(String),
    /// The driver metadata is incomplete, not valid JSON, or breaks a rule of the Integration
    /// API. The text names the problem.
    #[error("invalid driver metadata: {0}")]
    InvalidMetadata(String),
    /// An entity with this id exists already.
    #[error("an entity with the id `{0}` exists already")]
    DuplicateEntity(String),
    /// There is no entity with this id; it was removed.
    #[error("there is no entity with the id `{0}`")]
    UnknownEntity(String),
    /// The definition of an entity cannot be used. The text names the problem.
    #[error("invalid entity: {0}")]
    InvalidEntity(String),
    /// A device with this id exists already.
    #[error("a device with the id `{0}` exists already")]
    DuplicateDevice(String),
    /// There is no device with this id; it was removed.
    #[error("there is no device with the id `{0}`")]
    UnknownDevice(String),
    /// The certificate or the private key for secure WebSocket cannot be used. The text names
    /// the problem.
    #[cfg(feature = "tls")]
    #[error("invalid TLS configuration: {0}")]
    Tls(String),
    /// The integration is not running anymore, so the call had no effect.
    #[error("the integration has stopped")]
    Stopped,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_texts() {
        let bind = Error::Bind {
            addr: "127.0.0.1:9090".parse().unwrap(),
            source: std::io::Error::new(std::io::ErrorKind::AddrInUse, "address in use"),
        };
        assert_eq!(
            bind.to_string(),
            "cannot listen on 127.0.0.1:9090: address in use"
        );
        assert_eq!(
            Error::InvalidMetadata("missing field `version`".into()).to_string(),
            "invalid driver metadata: missing field `version`"
        );
        assert_eq!(
            Error::DuplicateEntity("switch.desk".into()).to_string(),
            "an entity with the id `switch.desk` exists already"
        );
        assert_eq!(
            Error::UnknownEntity("switch.desk".into()).to_string(),
            "there is no entity with the id `switch.desk`"
        );
        assert_eq!(
            Error::InvalidEntity("no id".into()).to_string(),
            "invalid entity: no id"
        );
        assert_eq!(
            Error::DuplicateDevice("bridge-1".into()).to_string(),
            "a device with the id `bridge-1` exists already"
        );
        assert_eq!(
            Error::UnknownDevice("bridge-1".into()).to_string(),
            "there is no device with the id `bridge-1`"
        );
        let environment = Error::InvalidEnvironment {
            name: "UC_INTEGRATION_HTTP_PORT",
            value: "abc".into(),
        };
        assert_eq!(
            environment.to_string(),
            "invalid value of the environment variable UC_INTEGRATION_HTTP_PORT: abc"
        );
        assert_eq!(Error::Stopped.to_string(), "the integration has stopped");
    }
}
