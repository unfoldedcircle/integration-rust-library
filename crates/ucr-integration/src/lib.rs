//! SDK for writing integration drivers for the Unfolded Circle Remote Two and Remote 3.
//!
//! An integration driver is a WebSocket server that speaks the
//! [Integration API](https://github.com/unfoldedcircle/core-api/tree/main/integration-api):
//! the Remote connects to the driver, sets it up, subscribes to its entities and sends them
//! commands.
