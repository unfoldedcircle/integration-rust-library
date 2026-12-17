//! SDK for writing integration drivers for the Unfolded Circle Remote Two and Remote 3.
//!
//! An integration driver is a WebSocket server that speaks the
//! [Integration API](https://github.com/unfoldedcircle/core-api/tree/main/integration-api):
//! the Remote connects to the driver, sets it up, subscribes to its entities and sends them
//! commands.

#[cfg(feature = "artwork")]
pub mod artwork;
mod auth;
pub mod config;
mod device;
pub mod discovery;
mod engine;
pub mod entity;
mod env;
mod error;
pub mod i18n;
mod integration;
#[cfg(feature = "logging")]
pub mod logging;
#[cfg(feature = "mdns")]
mod mdns;
pub mod media;
mod metadata;
mod protocol;
pub mod setup;
mod state;
#[cfg(test)]
mod strategies;
pub mod supervisor;
mod text;
#[cfg(feature = "tls")]
mod tls;
mod transport;
pub mod voice;

pub use device::{DeviceConnection, DeviceHandle, Wanted};
pub use error::Error;
pub use integration::{Integration, IntegrationBuilder, IntegrationHandle, ShutdownSignal};
pub use metadata::{Developer, DriverMetadata};
pub use state::{DeviceState, MessageTracing};
pub use text::Text;
#[cfg(feature = "tls")]
pub use tls::TlsConfig;

/// The version of the Integration API the library implements, sent to Remotes as `api` in the
/// driver version. It is not the version of the `uc_api` crate.
pub const INTEGRATION_API_VERSION: &str = "0.20.1";
