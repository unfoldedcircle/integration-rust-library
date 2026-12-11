//! A driver with a setup flow: the user enters an address on the first page, then a PIN until
//! it is right (1234), then confirms. The device is imaginary.
//!
//! Run it with `cargo run --example setup`, register it in the Remote as an external
//! integration with the URL `ws://<address of this computer>:9090` and start its setup.

use tracing::info;
use ucr_integration::logging::Level;
use ucr_integration::setup::{Confirmation, Field, Form, SetupContext, SetupError};
use ucr_integration::{DriverMetadata, Error, Integration, MessageTracing, Text};

/// The setup, from the values of the first page to its result.
async fn setup(mut ctx: SetupContext) -> Result<(), SetupError> {
    let address = ctx.values().text("address")?.to_owned();
    info!(
        reconfigure = ctx.reconfigure(),
        language = ctx.language(),
        "setup for {address}"
    );
    if address.is_empty() {
        return Err(SetupError::not_found("No address was entered."));
    }

    // A question the user can get wrong: ask until the answer is right.
    let pairing = Form::new(Text::en("Pairing").with("de", "Koppeln"))
        .field(Field::label(
            "info",
            "Note",
            "The PIN of this example is 1234.",
        ))
        .field(Field::number("pin", "PIN", 0).min(0).max(9999));
    let mut input = ctx.ask(pairing.clone()).await?;
    while input.parse::<u16>("pin")? != 1234 {
        input = ctx
            .ask_again(pairing.clone(), "This is not the PIN of the device.")
            .await?;
    }

    ctx.confirm(
        Confirmation::new("Almost done")
            .message("Press the button on the device, then continue.")
            .footer("The button is on the back."),
    )
    .await?;

    // A real driver stores its configuration and adds its entities here.
    info!("setup completed for {address}");
    Ok(())
}

#[tokio::main]
async fn main() -> Result<(), Error> {
    // The debug level shows the traced messages.
    ucr_integration::logging::init_with_level(Level::Debug);

    // The first page of the setup is part of the metadata: the Remote shows it before it
    // starts the flow.
    let first_page = Form::new("Connect to the device")
        .field(Field::text("address", "IP address").pattern(r"^[0-9a-zA-Z.:-]*$"));
    let metadata =
        DriverMetadata::new("setup-example", "Setup example", env!("CARGO_PKG_VERSION"))?
            .with_setup_form(first_page);

    let integration = Integration::builder(metadata)
        .setup(setup)
        // Traced messages show the conversation; the values the user enters are replaced.
        .message_tracing(MessageTracing::All)
        .bind()
        .await?;
    info!("listening on {}", integration.local_addr());

    // Until Ctrl-C or SIGTERM.
    integration.run_until_shutdown().await
}
