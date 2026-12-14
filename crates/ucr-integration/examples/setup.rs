//! A driver with a setup flow: the user enters an address, waits on a page that moves on by
//! itself while the driver connects, enters a PIN until it is right (0815), then confirms. The
//! device is imaginary. The first page only says what the example does: the Remote keeps it
//! until the version of the driver changes.
//!
//! Run it with `cargo run --example setup`, register it in the Remote as an external
//! integration with the URL `ws://<address of this computer>:9095` and start its setup.

use tracing::info;
use ucr_integration::i18n::{Args, Catalog, CatalogError};
use ucr_integration::logging::Level;
use ucr_integration::setup::{Confirmation, Field, Form, SetupContext, SetupError};
use ucr_integration::{DriverMetadata, Integration, MessageTracing};

/// The texts of the example in all its languages, from `examples/locales/setup`: one
/// document per language. Here they are part of the binary. A driver that ships its
/// documents next to its binary reads them with `Catalog::from_dir`, and gets a new
/// language with a new file.
fn texts() -> Result<Catalog, CatalogError> {
    Catalog::builder()
        .language("en_US", include_str!("locales/setup/en_US.json"))
        .language("de_DE", include_str!("locales/setup/de_DE.json"))
        .build()
}

/// The PIN the example asks for.
const PIN: &str = "0815";

/// Connects to the imaginary device, which takes 2 seconds.
async fn connect(_address: &str) {
    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
}

/// The setup, from the address to its result.
async fn setup(mut ctx: SetupContext, texts: Catalog) -> Result<(), SetupError> {
    let address = Field::text("address", texts.text("address.label"));
    let form = Form::new(texts.text("address.title")).field(address.pattern(r"^[0-9a-zA-Z.:-]*$"));
    let address = ctx.ask(form).await?.text("address")?.to_owned();
    info!(
        reconfigure = ctx.reconfigure(),
        language = ctx.language(),
        "setup for {address}"
    );
    if address.is_empty() {
        return Err(SetupError::not_found(texts.text("error.no_address")));
    }

    // Work while a page is shown: the page moves on by itself when the work is done.
    let address_arg = Args::new().with("address", address.as_str());
    let connecting = Confirmation::new(texts.text("connect.title"))
        .message(texts.format("connect.message", &address_arg));
    ctx.wait_for(connecting, connect(&address)).await?;

    // A question the user can get wrong: ask until the answer is right.
    // A text with a parameter.
    let note = texts.format("pairing.note_text", &Args::new().with("pin", PIN));
    // A PIN is text: a number field would lose a leading zero.
    let pairing = Form::new(texts.text("pairing.title"))
        .field(Field::label("info", texts.text("pairing.note"), note))
        .field(Field::text("pin", texts.text("pairing.pin")).pattern("^[0-9]{4}$"));
    let mut input = ctx.ask(pairing.clone()).await?;
    while input.text("pin")? != PIN {
        input = ctx
            .ask_again(pairing.clone(), texts.text("pairing.wrong_pin"))
            .await?;
    }

    ctx.confirm(
        Confirmation::new(texts.text("confirm.title"))
            .message(texts.text("confirm.message"))
            .footer(texts.text("confirm.footer")),
    )
    .await?;

    // A real driver stores its configuration and adds its entities here.
    info!("setup completed for {address}");
    Ok(())
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // The debug level shows the traced messages.
    ucr_integration::logging::init_with_level(Level::Debug);

    // The first page of the setup is part of the metadata: the Remote shows it before it
    // starts the flow, and keeps it until the version of the driver changes. So it only says
    // what the example does; the questions are in the flow.
    let texts = texts()?;
    let intro = Field::label("info", texts.text("intro.label"), texts.text("intro.text"));
    let first_page = Form::new(texts.text("intro.title")).field(intro);
    let metadata =
        DriverMetadata::new("setup-example", "Setup example", env!("CARGO_PKG_VERSION"))?
            // Its own port, so that several examples can run and be configured at once.
            .with_port(9095)
            .with_setup_form(first_page);

    let integration = Integration::builder(metadata)
        .setup(move |ctx| setup(ctx, texts.clone()))
        // Traced messages show the conversation; the values the user enters are replaced.
        .message_tracing(MessageTracing::All)
        .bind()
        .await?;
    info!("listening on {}", integration.local_addr());

    // Until Ctrl-C or SIGTERM.
    integration.run_until_shutdown().await?;
    Ok(())
}
