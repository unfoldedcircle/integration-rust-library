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
    /// The driver metadata is incomplete or not valid JSON. The text names the problem.
    #[error("invalid driver metadata: {0}")]
    InvalidMetadata(String),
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
        assert_eq!(Error::Stopped.to_string(), "the integration has stopped");
    }
}
