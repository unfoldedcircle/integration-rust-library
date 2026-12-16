//! Setting up a driver: the conversation with the user at a Remote.
//!
//! A driver has one [`SetupFlow`], an asynchronous function that asks the user questions
//! through a [`SetupContext`] and returns when the driver is set up. Register it with
//! [`IntegrationBuilder::setup`](crate::IntegrationBuilder::setup).

mod devices;
mod error;
mod form;
#[cfg(any(test, feature = "testing"))]
mod script;
mod values;

use std::future::Future;
use std::panic::AssertUnwindSafe;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use futures_util::FutureExt;
use tokio::sync::mpsc;
use tokio::time::{Instant, MissedTickBehavior};
use tokio_util::sync::CancellationToken;
use tracing::{debug, error};

pub use self::devices::{
    Candidate, DeviceSetup, DeviceSetupFlow, MenuAction, Search, SearchContext, SettingsContext,
    SetupUi, field_ids,
};
pub use self::error::{SetupError, SetupErrorKind};
pub use self::form::{Confirmation, DropdownField, Field, Form, NumberField, TextField};
#[cfg(any(test, feature = "testing"))]
pub use self::script::{SetupScript, ShownPage};
pub use self::values::InputValues;
use crate::discovery::Discovery;
use crate::engine::Command;
use crate::engine::core::Input;
use crate::i18n::Catalog;
use crate::{IntegrationHandle, Text};

/// How often the Remote is shown that a flow is still working.
const PROGRESS_INTERVAL: Duration = Duration::from_secs(10);
/// How long a flow has to return after its setup was aborted.
const ABORT_GRACE: Duration = Duration::from_secs(5);
/// How long a flow waits after an answer of the user before it sends the next page or the
/// result, for a Remote whose web configurator can miss a page that comes at once.
pub(crate) const SETUP_PAGE_DELAY: Duration = Duration::from_millis(100);

/// The setup of a driver, as a conversation with the user.
///
/// The library calls [`run`](Self::run) when a user starts the setup of the driver in a Remote
/// or in the web configurator, on a task of its own. The flow asks its questions through the
/// [`SetupContext`]; each question returns when the user has answered. When the flow returns
/// `Ok`, the Remote completes the setup; when it returns an error, the Remote shows it.
///
/// A function is a flow:
///
/// ```
/// use ucr_integration::setup::{Confirmation, Field, Form, SetupContext, SetupError};
///
/// # struct Hub;
/// # impl Hub {
/// #     async fn connect(_: &str) -> Result<Hub, std::io::Error> { Ok(Hub) }
/// #     async fn pair(&self, _: &str) -> bool { true }
/// # }
/// async fn setup(mut ctx: SetupContext) -> Result<(), SetupError> {
///     // The values of the intro page, which the Remote shows from the driver metadata.
///     let address = ctx.values().text("address")?.to_owned();
///     let hub = Hub::connect(&address)
///         .await
///         .map_err(|e| SetupError::connection_refused(e.to_string()))?;
///
///     // Ask until the PIN is right. A text field keeps a leading zero.
///     let pin = Field::text("pin", "PIN shown on the hub").pattern("^[0-9]{4}$");
///     let form = Form::new("Pairing").field(pin);
///     let mut input = ctx.ask(form.clone()).await?;
///     while !hub.pair(input.text("pin")?).await {
///         input = ctx.ask_again(form.clone(), "Wrong PIN").await?;
///     }
///
///     ctx.confirm(Confirmation::new("Press the button on the hub")).await?;
///     // Store the configuration and add the entities here.
///     Ok(())
/// }
/// # fn is_flow(_: impl ucr_integration::setup::SetupFlow) {}
/// # is_flow(setup);
/// ```
///
/// # When a setup is aborted
///
/// The user can abort a setup at any time, and the UI of the Remote aborts one after its own
/// timeout. The library ends a setup that takes longer than a setup timeout only if the driver
/// sets one (see
/// [`IntegrationBuilder::setup_timeout`](crate::IntegrationBuilder::setup_timeout)); there is
/// none by default. The flow
/// sees it as a [`SetupError`] of the kind
/// [`Aborted`](SetupErrorKind::Aborted) from the question it is waiting on, or from its next
/// one. Return it, as `?` does, after releasing what the setup holds, such as a pairing mode of
/// the device. A flow that has not returned 5 seconds after the abort is dropped: its local
/// variables are dropped, the code after its current `await` does not run.
///
/// Only one flow runs at a time: when a setup is started while an aborted flow has not
/// returned yet, the new flow starts after it. Do not block the thread in a flow.
///
/// A panic in a flow is caught: the setup ends with an error the user sees. This needs unwinding: built with `panic = "abort"`, the driver ends instead.
pub trait SetupFlow: Send + Sync + 'static {
    /// Runs a setup from its start to its result.
    fn run(&self, ctx: SetupContext) -> impl Future<Output = Result<(), SetupError>> + Send;

    /// The ids of the fields the flow reads from the intro page, the page of
    /// `setup_data_schema` in the driver metadata. Binding logs a warning for each one the
    /// intro page lacks (see [`IntegrationBuilder::setup`](crate::IntegrationBuilder::setup)).
    /// None by default. A flow that runs another one, such as a
    /// [`DeviceSetupFlow`], returns the ids of the inner flow with its own.
    fn intro_fields(&self) -> Vec<String> {
        Vec::new()
    }
}

impl<F, Fut> SetupFlow for F
where
    F: Fn(SetupContext) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = Result<(), SetupError>> + Send,
{
    fn run(&self, ctx: SetupContext) -> impl Future<Output = Result<(), SetupError>> + Send {
        self(ctx)
    }
}

/// How a setup was started.
#[derive(Debug)]
pub(crate) struct SetupRequest {
    pub(crate) reconfigure: bool,
    pub(crate) values: InputValues,
    pub(crate) language: Option<String>,
    /// How long to wait after an answer of the user before the next page or the result.
    pub(crate) page_delay: Duration,
}

/// A page for the user.
#[derive(Debug)]
pub(crate) enum Page {
    Input(Form),
    Confirmation(Confirmation),
}

/// The answer of the user to a page.
#[derive(Debug)]
pub(crate) enum UserData {
    Input(InputValues),
    Confirm(bool),
}

/// The running setup, as its [`SetupFlow`] sees it.
///
/// # Cancel safety
///
/// [`ask`](Self::ask), [`ask_again`](Self::ask_again), [`confirm`](Self::confirm) and
/// [`wait_for`](Self::wait_for) are cancel safe: a flow can give up a question, for example
/// with a timeout, and ask the next one. The next question gets the answer to its own page; an
/// answer to the page given up that arrives while the flow waits for the next one is dropped.
///
/// One case remains, because the answer of the Remote does not say which page it answers: an
/// answer to the page given up that reaches the driver only after the flow sent the next page
/// counts as the answer to the next page, if both pages are of the same kind. A form then gets
/// the values of the other form; a confirmation the user's answer to the other confirmation.
/// An answer of the other kind is refused. Give the user time to answer before giving a
/// question up, and check the values a form returns.
#[derive(Debug)]
pub struct SetupContext {
    setup: u64,
    request: SetupRequest,
    integration: IntegrationHandle,
    /// The answers of the user, with the number of their page. Closed when the setup is
    /// aborted.
    replies: mpsc::Receiver<(u64, UserData)>,
    /// The number of the page shown last.
    page: u64,
    /// The wait after an answer of the user, shared with the task that reports the result.
    pace: Arc<Pace>,
    /// Cancelled when the setup is aborted.
    aborted: CancellationToken,
    /// The script that answers the pages instead of a Remote, in the tests of a driver.
    #[cfg(any(test, feature = "testing"))]
    script: Option<Arc<std::sync::Mutex<script::State>>>,
    /// Whether the page shown is one of [`wait_for`](Self::wait_for), for the script.
    #[cfg(any(test, feature = "testing"))]
    waiting: bool,
}

impl SetupContext {
    /// Discovery, to find the devices of the driver in the local network and offer them to
    /// the user. See [`discovery`](crate::discovery).
    pub fn discovery(&self) -> Discovery {
        self.integration.discovery()
    }

    /// The running driver, to add its devices and entities, for example, once the setup has
    /// what it needs. It is the handle [`Integration::handle`](crate::Integration::handle)
    /// returns, and works after the flow has returned as well.
    pub fn integration(&self) -> &IntegrationHandle {
        &self.integration
    }

    /// Waits until the setup is aborted: by the user, by the Remote, because the Remote
    /// disconnected, because the setup took longer than the setup timeout, or because the
    /// same Remote started another setup. In each case the flow should release what the
    /// setup holds, such as a pairing mode of the device.
    ///
    /// The questions of the context fail when the setup is aborted. This is for a flow that
    /// waits on something else, such as a search or the pairing of a device, and should end
    /// that at once and store nothing:
    ///
    /// ```
    /// # use ucr_integration::setup::{SetupContext, SetupError};
    /// # async fn pair() -> Result<(), SetupError> { Ok(()) }
    /// # async fn flow(ctx: SetupContext) -> Result<(), SetupError> {
    /// tokio::select! {
    ///     () = ctx.aborted() => return Err(SetupError::aborted()),
    ///     paired = pair() => paired?,
    /// }
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// To wait for it while the context is lent to another call, take an
    /// [`abort_signal`](Self::abort_signal) first.
    pub async fn aborted(&self) {
        self.aborted.cancelled().await;
    }

    /// Whether the setup is aborted.
    pub fn is_aborted(&self) -> bool {
        self.aborted.is_cancelled()
    }

    /// The abort of the setup, to wait for or check while the context is lent to another
    /// call, such as a pairing that asks the user questions:
    ///
    /// ```
    /// # use ucr_integration::setup::{SetupContext, SetupError};
    /// # async fn pair(_: &mut SetupContext) -> Result<(), SetupError> { Ok(()) }
    /// # async fn flow(mut ctx: SetupContext) -> Result<(), SetupError> {
    /// let abort = ctx.abort_signal();
    /// tokio::select! {
    ///     () = abort.aborted() => return Err(SetupError::aborted()),
    ///     paired = pair(&mut ctx) => paired?,
    /// }
    /// # Ok(())
    /// # }
    /// ```
    pub fn abort_signal(&self) -> AbortSignal {
        AbortSignal(self.aborted.clone())
    }

    /// Whether the driver is set up already and the user wants to change its configuration.
    pub fn reconfigure(&self) -> bool {
        self.request.reconfigure
    }

    /// The language of the user, for example `en` or `de_CH`, if the Remote told it.
    ///
    /// A flow that has its texts in several languages needs to send only this one and English.
    pub fn language(&self) -> Option<&str> {
        self.request.language.as_deref()
    }

    /// The values of the intro page, which the Remote shows before the flow starts. That page
    /// is `setup_data_schema` of the driver metadata, see
    /// [`DriverMetadata::with_setup_form`](crate::DriverMetadata::with_setup_form).
    pub fn values(&self) -> &InputValues {
        &self.request.values
    }

    /// Shows the user a form and waits for the values.
    ///
    /// Cancel safe, see [cancel safety](Self#cancel-safety).
    ///
    /// # Errors
    ///
    /// A [`SetupError`] of the kind [`Aborted`](SetupErrorKind::Aborted) if the setup was
    /// aborted.
    pub async fn ask(&mut self, form: Form) -> Result<InputValues, SetupError> {
        self.input(form, None).await
    }

    /// Shows the user a form again, with a message that says what was wrong with the values,
    /// and waits for the new values.
    ///
    /// Cancel safe, see [cancel safety](Self#cancel-safety).
    ///
    /// Use it for input the user can correct, such as a wrong PIN or an address that cannot be
    /// reached, instead of failing the setup.
    ///
    /// # Errors
    ///
    /// A [`SetupError`] of the kind [`Aborted`](SetupErrorKind::Aborted) if the setup was
    /// aborted.
    pub async fn ask_again(
        &mut self,
        form: Form,
        message: impl Into<Text>,
    ) -> Result<InputValues, SetupError> {
        self.input(form, Some(message.into())).await
    }

    /// Shows the user a confirmation page and waits until the user continues.
    ///
    /// Cancel safe, see [cancel safety](Self#cancel-safety).
    ///
    /// To show the page again with what went wrong, give it an
    /// [`error`](Confirmation::error).
    ///
    /// # Errors
    ///
    /// A [`SetupError`] of the kind [`Aborted`](SetupErrorKind::Aborted) if the user declined
    /// or the setup was aborted.
    pub async fn confirm(&mut self, confirmation: Confirmation) -> Result<(), SetupError> {
        match self.show_confirmation(confirmation).await? {
            UserData::Confirm(true) => Ok(()),
            _ => Err(SetupError::aborted()),
        }
    }

    /// Shows the user a confirmation page while the flow does some work, and returns the
    /// value of the work when it is done, without waiting for the user. The next page or the
    /// result of the flow then replaces the page on the Remote.
    ///
    /// Use it for a page that waits for something the user does elsewhere, such as pressing
    /// the button of a device:
    ///
    /// ```
    /// use ucr_integration::setup::{Confirmation, SetupContext, SetupError};
    ///
    /// # struct Hub;
    /// # impl Hub {
    /// #     async fn button_pressed(&self) -> String { String::new() }
    /// # }
    /// async fn link(ctx: &mut SetupContext, hub: &Hub) -> Result<String, SetupError> {
    ///     let page = Confirmation::new("Link the hub").message("Press the button on the hub.");
    ///     let token = ctx.wait_for(page, hub.button_pressed()).await?;
    ///     Ok(token)
    /// }
    /// ```
    ///
    /// If the user continues before the work is done, the Remote waits for the next page as
    /// after any page. There is no time limit of its own; the setup timeout applies if one is set.
    ///
    /// Cancel safe, see [cancel safety](Self#cancel-safety).
    ///
    /// # Errors
    ///
    /// A [`SetupError`] of the kind [`Aborted`](SetupErrorKind::Aborted) if the user declined
    /// or the setup was aborted. The work is dropped then.
    pub async fn wait_for<T>(
        &mut self,
        page: Confirmation,
        work: impl Future<Output = T> + Send,
    ) -> Result<T, SetupError> {
        let aborted = self.aborted.clone();
        #[cfg(any(test, feature = "testing"))]
        {
            self.waiting = true;
        }
        let shown = async {
            match self.show_confirmation(page).await? {
                // The user continues before the work is done: it goes on.
                UserData::Confirm(true) => std::future::pending().await,
                _ => Err(SetupError::aborted()),
            }
        };
        let result = tokio::select! {
            biased;
            () = aborted.cancelled() => Err(SetupError::aborted()),
            value = work => Ok(value),
            result = shown => result,
        };
        #[cfg(any(test, feature = "testing"))]
        {
            self.waiting = false;
        }
        result
    }

    async fn show_confirmation(
        &mut self,
        mut confirmation: Confirmation,
    ) -> Result<UserData, SetupError> {
        let error = confirmation.take_error();
        self.show(Page::Confirmation(confirmation), error).await
    }

    async fn input(
        &mut self,
        form: Form,
        invalid: Option<Text>,
    ) -> Result<InputValues, SetupError> {
        match self.show(Page::Input(form), invalid).await? {
            UserData::Input(values) => Ok(values),
            UserData::Confirm(_) => Err(SetupError::aborted()),
        }
    }

    /// Sends a page to the Remote and waits for the answer.
    ///
    /// Cancel safe: a flow that gives up a question, for example with a timeout, and asks the
    /// next one gets the answer to the next one. A late answer to the page it gave up is
    /// dropped.
    async fn show(&mut self, page: Page, invalid: Option<Text>) -> Result<UserData, SetupError> {
        #[cfg(any(test, feature = "testing"))]
        if let Some(script) = self.script.clone() {
            let (waiting, aborted) = (self.waiting, self.aborted.clone());
            return script::answer(&script, &page, invalid.as_ref(), waiting, &aborted).await;
        }
        // Answers to pages the flow gave up. The user answered all the same.
        while self.replies.try_recv().is_ok() {
            self.pace.answered();
        }
        self.pace.wait().await;
        self.page += 1;
        let id = match &page {
            Page::Input(form) => form.page_id(),
            Page::Confirmation(confirmation) => confirmation.page_id(),
        };
        debug!(
            setup = self.setup,
            number = self.page,
            id,
            "shows a setup page"
        );
        let page = Input::SetupPage {
            setup: self.setup,
            number: self.page,
            page,
            invalid,
        };
        let sent = self.integration.sender().send(Command::Input(page)).await;
        sent.map_err(|_| SetupError::aborted())?;
        loop {
            match self.replies.recv().await {
                Some((number, data)) if number == self.page => {
                    self.pace.answered();
                    return Ok(data);
                }
                Some((number, _)) => {
                    self.pace.answered();
                    debug!(number, "dropped the answer to an earlier page");
                }
                None => return Err(SetupError::aborted()),
            }
        }
    }
}

#[cfg(test)]
impl SetupContext {
    /// A context for a unit test that shows no page: nobody answers, and a question fails as
    /// aborted.
    pub(crate) fn for_test(reconfigure: bool) -> Self {
        let (engine, _) = mpsc::channel(1);
        let (_, replies) = mpsc::channel(1);
        let request = SetupRequest {
            reconfigure,
            values: InputValues::default(),
            language: None,
            page_delay: Duration::ZERO,
        };
        Self {
            setup: 1,
            request,
            integration: IntegrationHandle::new(
                engine,
                Duration::from_secs(10),
                Discovery::new(Vec::new()),
            ),
            replies,
            page: 0,
            pace: Arc::new(Pace {
                delay: Duration::ZERO,
                answered: std::sync::Mutex::new(Instant::now()),
            }),
            aborted: CancellationToken::new(),
            script: None,
            waiting: false,
        }
    }
}

/// The abort of a setup, to wait for or check next to a [`SetupContext`] that is lent to
/// another call. Taken with [`SetupContext::abort_signal`]; a clone is the same signal.
#[derive(Debug, Clone)]
pub struct AbortSignal(CancellationToken);

impl AbortSignal {
    /// Waits until the setup is aborted, as [`SetupContext::aborted`] does.
    pub async fn aborted(&self) {
        self.0.cancelled().await;
    }

    /// Whether the setup is aborted.
    pub fn is_aborted(&self) -> bool {
        self.0.is_cancelled()
    }
}

/// The wait after an answer of the user before the Remote gets the next page or the result,
/// for a Remote whose web configurator can miss one that comes at once.
#[derive(Debug)]
struct Pace {
    /// Zero for a Remote that needs no wait.
    delay: Duration,
    /// When the user answered last, or the setup was started.
    answered: std::sync::Mutex<Instant>,
}

impl Pace {
    fn answered(&self) {
        *self.answered.lock().unwrap_or_else(|e| e.into_inner()) = Instant::now();
    }

    /// Waits until the delay has passed since the last answer.
    async fn wait(&self) {
        if self.delay.is_zero() {
            return;
        }
        let answered = *self.answered.lock().unwrap_or_else(|e| e.into_inner());
        tokio::time::sleep_until(answered + self.delay).await;
    }
}

type FlowCall = Pin<Box<dyn Future<Output = Result<(), SetupError>> + Send>>;
/// A [`SetupFlow`] of any type.
pub(crate) type ErasedFlow = Arc<dyn Fn(SetupContext) -> FlowCall + Send + Sync>;

pub(crate) fn erase(flow: impl SetupFlow) -> ErasedFlow {
    let flow = Arc::new(flow);
    Arc::new(move |ctx| {
        let flow = flow.clone();
        Box::pin(async move { flow.run(ctx).await })
    })
}

/// The engine's side of a running flow.
pub(crate) struct FlowLink {
    pub(crate) setup: u64,
    /// The answers of the user. Dropping it fails the questions of the flow as aborted.
    pub(crate) replies: mpsc::Sender<(u64, UserData)>,
    /// Cancelled when the setup is aborted.
    pub(crate) aborted: CancellationToken,
}

/// Starts the task that runs a flow for a setup and reports its result to the engine.
pub(crate) fn spawn(
    flow: &ErasedFlow,
    setup: u64,
    request: SetupRequest,
    integration: IntegrationHandle,
    timeout: Option<Duration>,
) -> FlowLink {
    // The core accepts an answer only while a page is shown: one place for it, and one for a
    // late answer to a page the flow gave up.
    let (replies, replies_rx) = mpsc::channel(2);
    let aborted = CancellationToken::new();
    let engine = integration.sender().clone();
    let pace = Arc::new(Pace {
        delay: request.page_delay,
        answered: std::sync::Mutex::new(Instant::now()),
    });
    let ctx = SetupContext {
        setup,
        request,
        integration,
        replies: replies_rx,
        page: 0,
        pace: pace.clone(),
        aborted: aborted.clone(),
        #[cfg(any(test, feature = "testing"))]
        script: None,
        #[cfg(any(test, feature = "testing"))]
        waiting: false,
    };
    let task = run(flow.clone(), ctx, engine, aborted.clone(), timeout, pace);
    tokio::spawn(task);
    FlowLink {
        setup,
        replies,
        aborted,
    }
}

async fn run(
    flow: ErasedFlow,
    ctx: SetupContext,
    engine: mpsc::Sender<Command>,
    aborted: CancellationToken,
    timeout: Option<Duration>,
    pace: Arc<Pace>,
) {
    let setup = ctx.setup;
    // The flow is driver code: a panic must not go unanswered. Unwind safety: nothing of the
    // flow is used after a panic.
    let call = AssertUnwindSafe(async { flow(ctx).await }).catch_unwind();
    tokio::pin!(call);
    let mut progress =
        tokio::time::interval_at(Instant::now() + PROGRESS_INTERVAL, PROGRESS_INTERVAL);
    progress.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let grace = async {
        aborted.cancelled().await;
        tokio::time::sleep(ABORT_GRACE).await;
    };
    tokio::pin!(grace);
    // Reported once; the engine then aborts the setup, which ends the flow as above.
    let mut timed_out = false;
    let expiry = async {
        match timeout {
            Some(timeout) => tokio::time::sleep(timeout).await,
            None => std::future::pending().await,
        }
    };
    tokio::pin!(expiry);

    let result = loop {
        tokio::select! {
            result = &mut call => break match result {
                Ok(result) => result,
                Err(_) => {
                    error!("the setup flow panicked");
                    Err(SetupError::other(
                        Catalog::library().text("setup.error.unexpected"),
                    ))
                }
            },
            () = &mut grace => break Err(SetupError::aborted()),
            () = &mut expiry, if !timed_out => {
                timed_out = true;
                if engine.send(Command::Input(Input::SetupTimedOut { setup })).await.is_err() {
                    return;
                }
            }
            _ = progress.tick() => {
                let progress = Command::Input(Input::SetupProgress { setup });
                if engine.send(progress).await.is_err() {
                    return;
                }
            }
        }
    };
    // The result ends the setup at the Remote, as a page would follow the last answer.
    pace.wait().await;
    // An error means the engine has stopped.
    let finished = Input::SetupFinished { setup, result };
    let _ = engine.send(Command::Input(finished)).await;
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    /// A flow that asks for a name, then for a confirmation, and fails if the name is `fail`.
    async fn flow(mut ctx: SetupContext) -> Result<(), SetupError> {
        assert!(ctx.reconfigure());
        assert_eq!(ctx.language(), Some("de"));
        assert_eq!(ctx.values().get("first"), Some("1"));

        let input = ctx.ask(Form::new("Name")).await?;
        match input.text("name")? {
            "fail" => return Err(SetupError::not_found("nothing there")),
            "panic" => panic!("the flow panics"),
            "again" => {
                ctx.ask_again(Form::new("Name"), "Not this name").await?;
            }
            "impatient" => {
                // Gives the confirmation up, then needs the answer to the next question.
                let sure = ctx.confirm(Confirmation::new("Sure?"));
                let _ = tokio::time::timeout(Duration::from_millis(50), sure).await;
                let input = ctx.ask(Form::new("Name")).await?;
                if input.text("name")? != "second" {
                    return Err(SetupError::not_found("the answer to another page"));
                }
            }
            "late" => {
                // Gives the confirmation up, and the late answer to it waits in the queue
                // when the next question comes.
                // The time out includes the wait before the page.
                let sure = ctx.confirm(Confirmation::new("Sure?"));
                let _ = tokio::time::timeout(Duration::from_millis(150), sure).await;
                tokio::time::sleep(Duration::from_millis(100)).await;
                ctx.ask(Form::new("Name")).await?;
            }
            "work" => tokio::time::sleep(PROGRESS_INTERVAL * 2 + Duration::from_secs(1)).await,
            "lend" => {
                // Waits for the abort while the context is lent to another call.
                let abort = ctx.abort_signal();
                let lent = async {
                    let _ctx = &mut ctx;
                    std::future::pending::<()>().await;
                };
                tokio::select! {
                    () = abort.aborted() => {}
                    () = lent => {}
                }
                assert!(abort.is_aborted() && ctx.is_aborted());
                return Err(SetupError::not_found("aborted while lent"));
            }
            "ignore-abort" => {
                let _ = ctx.confirm(Confirmation::new("Sure?")).await;
                std::future::pending::<()>().await;
            }
            _ => {}
        }
        ctx.confirm(Confirmation::new("Sure?")).await
    }

    struct Fixture {
        link: FlowLink,
        engine: mpsc::Receiver<Command>,
        /// The number of the last page.
        shown: u64,
    }

    impl Fixture {
        fn start() -> Self {
            Self::start_with(None, Duration::ZERO)
        }

        fn start_with(timeout: Option<Duration>, page_delay: Duration) -> Self {
            let (engine_tx, engine) = mpsc::channel(8);
            let request = SetupRequest {
                reconfigure: true,
                values: InputValues::new(HashMap::from([("first".to_owned(), "1".to_owned())])),
                language: Some("de".to_owned()),
                page_delay,
            };
            let link = spawn(
                &erase(flow),
                3,
                request,
                IntegrationHandle::new(
                    engine_tx,
                    Duration::from_secs(10),
                    Discovery::new(Vec::new()),
                ),
                timeout,
            );
            Self {
                link,
                engine,
                shown: 0,
            }
        }

        async fn input(&mut self) -> Input {
            match self.engine.recv().await {
                Some(Command::Input(input)) => input,
                _ => panic!("the flow sends an input"),
            }
        }

        /// Waits for a page and tells whether it is a form, and whether it has a message.
        async fn page(&mut self) -> (&'static str, bool) {
            match self.input().await {
                Input::SetupPage {
                    setup: 3,
                    number,
                    page,
                    invalid,
                } => {
                    self.shown = number;
                    let kind = match page {
                        Page::Input(_) => "form",
                        Page::Confirmation(_) => "confirmation",
                    };
                    (kind, invalid.is_some())
                }
                other => panic!("not a page: {other:?}"),
            }
        }

        async fn answer_name(&mut self, name: &str) {
            assert_eq!(self.page().await, ("form", false));
            let values = HashMap::from([("name".to_owned(), name.to_owned())]);
            self.reply(UserData::Input(InputValues::new(values))).await;
        }

        /// Answers the last page.
        async fn reply(&mut self, data: UserData) {
            self.link.replies.send((self.shown, data)).await.unwrap();
        }

        async fn result(&mut self) -> Result<(), SetupError> {
            match self.input().await {
                Input::SetupFinished { setup: 3, result } => result,
                other => panic!("not a result: {other:?}"),
            }
        }
    }

    #[tokio::test]
    async fn questions_are_answered_and_the_result_is_reported() {
        let mut flow = Fixture::start();
        flow.answer_name("ok").await;
        assert_eq!(flow.page().await, ("confirmation", false));
        flow.reply(UserData::Confirm(true)).await;
        assert_eq!(flow.result().await, Ok(()));

        let mut flow = Fixture::start();
        flow.answer_name("fail").await;
        assert_eq!(
            flow.result().await,
            Err(SetupError::not_found("nothing there"))
        );
    }

    #[tokio::test]
    async fn a_late_answer_to_a_page_given_up_is_dropped() {
        let mut flow = Fixture::start();
        flow.answer_name("impatient").await;
        assert_eq!(flow.page().await, ("confirmation", false));
        let given_up = flow.shown;
        assert_eq!(flow.page().await, ("form", false));
        let late = (given_up, UserData::Confirm(true));
        flow.link.replies.send(late).await.unwrap();
        let values = HashMap::from([("name".to_owned(), "second".to_owned())]);
        flow.reply(UserData::Input(InputValues::new(values))).await;
        assert_eq!(flow.page().await, ("confirmation", false));
        flow.reply(UserData::Confirm(true)).await;
        assert_eq!(flow.result().await, Ok(()));
    }

    #[tokio::test(start_paused = true)]
    async fn a_page_waits_after_the_answer_when_the_remote_needs_it() {
        for delay in [Duration::ZERO, SETUP_PAGE_DELAY] {
            let mut flow = Fixture::start_with(None, delay);
            let started = Instant::now();
            flow.answer_name("ok").await;
            assert_eq!(started.elapsed(), delay, "the first page");
            let answered = Instant::now();
            assert_eq!(flow.page().await, ("confirmation", false));
            assert_eq!(answered.elapsed(), delay, "the page after an answer");
            let answered = Instant::now();
            flow.reply(UserData::Confirm(true)).await;
            assert_eq!(flow.result().await, Ok(()));
            assert_eq!(answered.elapsed(), delay, "the result after an answer");
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_dropped_late_answer_starts_the_wait_too() {
        let mut flow = Fixture::start_with(None, SETUP_PAGE_DELAY);
        flow.answer_name("late").await;
        // The confirmation is shown 100 ms after the answer and given up 50 ms later; its
        // answer comes 70 ms after it was shown, and the flow asks the next question 150 ms
        // after it was shown.
        assert_eq!(flow.page().await, ("confirmation", false));
        let shown = Instant::now();
        let given_up = flow.shown;
        tokio::time::sleep(Duration::from_millis(70)).await;
        let late = (given_up, UserData::Confirm(true));
        flow.link.replies.send(late).await.unwrap();
        assert_eq!(flow.page().await, ("form", false));
        // The wait counts from when the flow found the answer, which is safe.
        assert_eq!(
            shown.elapsed(),
            Duration::from_millis(150) + SETUP_PAGE_DELAY
        );
    }

    #[tokio::test]
    async fn asking_again_carries_the_message() {
        let mut flow = Fixture::start();
        flow.answer_name("again").await;
        assert_eq!(flow.page().await, ("form", true));
    }

    #[tokio::test]
    async fn a_declined_confirmation_is_an_abort() {
        let mut flow = Fixture::start();
        flow.answer_name("ok").await;
        flow.page().await;
        flow.reply(UserData::Confirm(false)).await;
        assert_eq!(flow.result().await, Err(SetupError::aborted()));
    }

    #[tokio::test]
    async fn a_panic_is_reported_as_a_failure() {
        let mut flow = Fixture::start();
        flow.answer_name("panic").await;
        let error = flow.result().await.unwrap_err();
        assert_eq!(error.kind(), SetupErrorKind::Other);
    }

    #[tokio::test]
    async fn the_abort_signal_works_while_the_context_is_lent() {
        let mut flow = Fixture::start();
        flow.answer_name("lend").await;
        assert!(!flow.link.aborted.is_cancelled());
        flow.link.aborted.cancel();
        assert_eq!(
            flow.result().await,
            Err(SetupError::not_found("aborted while lent"))
        );
    }

    #[tokio::test]
    async fn an_abort_fails_the_pending_question() {
        let mut flow = Fixture::start();
        assert_eq!(flow.page().await, ("form", false));
        // What the engine does when the setup is aborted.
        let Fixture {
            link, mut engine, ..
        } = flow;
        link.aborted.cancel();
        drop(link.replies);

        match engine.recv().await {
            Some(Command::Input(Input::SetupFinished { result, .. })) => {
                assert_eq!(result, Err(SetupError::aborted()));
            }
            _ => panic!("the flow ends"),
        }
    }

    #[tokio::test(start_paused = true)]
    async fn progress_is_reported_while_the_flow_works() {
        let mut flow = Fixture::start();
        flow.answer_name("work").await;
        for _ in 0..2 {
            assert!(matches!(
                flow.input().await,
                Input::SetupProgress { setup: 3 }
            ));
        }
        assert_eq!(flow.page().await, ("confirmation", false));
    }

    #[tokio::test(start_paused = true)]
    async fn the_timeout_is_reported_once() {
        let timeout = Duration::from_secs(300);
        let mut flow = Fixture::start_with(Some(timeout), Duration::ZERO);
        let started = Instant::now();
        assert_eq!(flow.page().await, ("form", false));
        // Progress is reported in between; the engine sends it only while no page is shown.
        loop {
            match flow.input().await {
                Input::SetupProgress { setup: 3 } => {}
                Input::SetupTimedOut { setup: 3 } => break,
                other => panic!("not the timeout: {other:?}"),
            }
        }
        assert_eq!(started.elapsed(), timeout);

        // The engine aborts the setup; the flow ends, and the timeout is not reported again.
        let Fixture {
            link, mut engine, ..
        } = flow;
        link.aborted.cancel();
        drop(link.replies);
        loop {
            match engine.recv().await {
                Some(Command::Input(Input::SetupProgress { setup: 3 })) => {}
                Some(Command::Input(Input::SetupFinished { setup: 3, .. })) => break,
                Some(Command::Input(other)) => panic!("not the end of the flow: {other:?}"),
                _ => panic!("the flow ends"),
            }
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_flow_that_does_not_return_after_an_abort_is_dropped() {
        let mut flow = Fixture::start();
        flow.answer_name("ignore-abort").await;
        assert_eq!(flow.page().await, ("confirmation", false));
        let Fixture {
            link, mut engine, ..
        } = flow;
        let aborted_at = Instant::now();
        link.aborted.cancel();
        drop(link.replies);

        match engine.recv().await {
            Some(Command::Input(Input::SetupFinished { result, .. })) => {
                assert_eq!(result, Err(SetupError::aborted()));
            }
            _ => panic!("the flow is ended"),
        }
        assert_eq!(aborted_at.elapsed(), ABORT_GRACE);
    }
}
