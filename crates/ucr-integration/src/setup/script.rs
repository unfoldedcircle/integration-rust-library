//! A setup without a Remote, for the tests of a driver: the pages are answered from a script.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use tokio::sync::mpsc;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

use super::devices::{Search, SetupUi};
use super::{InputValues, Pace, Page, SetupContext, SetupError, SetupRequest, UserData};
use crate::discovery::Discovery;
use crate::i18n::Catalog;
use crate::{IntegrationHandle, Text};

/// A setup without a Remote, for the tests of a driver: the pages the driver shows are answered
/// from the script, in order, and recorded. Needs the feature `testing`; enable it in the
/// dev-dependencies of the driver:
///
/// ```toml
/// [dev-dependencies]
/// ucr-integration = { version = "…", features = ["testing"] }
/// ```
///
/// Each answer names the page it is for, by the [id](super::Form::id) of the page or, for a
/// page without an id, by its English title. A page the script does not expect, or a page
/// after the last answer, panics with what the flow showed, so the test fails there.
///
/// ```
/// use ucr_integration::setup::{Field, Form, SetupError, SetupScript, SetupUi};
///
/// async fn pair(ui: &mut SetupUi) -> Result<String, SetupError> {
///     let form = Form::new("Pairing").id("pin").field(Field::text("pin", "PIN"));
///     let mut input = ui.ask(form).await?;
///     while input.text("pin")? != "1234" {
///         input = ui.ask_again("Wrong PIN").await?;
///     }
///     Ok("paired".to_owned())
/// }
///
/// # #[tokio::main(flavor = "current_thread")]
/// # async fn main() {
/// let script = SetupScript::new()
///     .answer("pin", [("pin", "0000")])
///     .answer("pin", [("pin", "1234")]);
/// let mut ui = script.ui();
/// assert_eq!(pair(&mut ui).await.unwrap(), "paired");
///
/// let shown = script.shown();
/// assert_eq!(shown.len(), 2);
/// assert_eq!(shown[1].error(), Some("Wrong PIN"));
/// assert!(script.is_done());
/// # }
/// ```
///
/// [`ui`](Self::ui) is the [`SetupUi`] for [`DeviceSetup::pair`](super::DeviceSetup::pair) and
/// [`DeviceSetup::action`](super::DeviceSetup::action), [`search`](Self::search) the
/// [`Search`] for [`DeviceSetup::discover`](super::DeviceSetup::discover), and
/// [`context`](Self::context) the [`SetupContext`] for a [`SetupFlow`](super::SetupFlow) of
/// its own. Discovery finds nothing, and [`SetupContext::integration`] is a handle to no
/// running driver: its calls fail.
#[derive(Debug, Clone, Default)]
pub struct SetupScript {
    state: Arc<Mutex<State>>,
    reconfigure: bool,
    intro: InputValues,
    answers: InputValues,
    language: Option<String>,
    expert: bool,
    texts: Option<Catalog>,
}

/// The answers left and the pages shown, shared with the contexts of the script.
#[derive(Debug, Default)]
pub(super) struct State {
    answers: VecDeque<(String, Reply)>,
    shown: Vec<ShownPage>,
}

/// The answer of the script to a page.
#[derive(Debug)]
enum Reply {
    Values(InputValues),
    Confirm,
    Decline,
    Wait,
    Abort,
}

impl SetupScript {
    /// A script without answers: the first page fails the test.
    pub fn new() -> Self {
        Self::default()
    }

    fn then(self, page: &str, reply: Reply) -> Self {
        lock(&self.state)
            .answers
            .push_back((page.to_owned(), reply));
        self
    }

    /// Answers the form `page` with these values, by field id.
    #[must_use]
    pub fn answer<K: Into<String>, V: Into<String>>(
        self,
        page: &str,
        values: impl IntoIterator<Item = (K, V)>,
    ) -> Self {
        self.then(page, Reply::Values(values.into_iter().collect()))
    }

    /// Continues on the confirmation page `page`.
    #[must_use]
    pub fn confirm(self, page: &str) -> Self {
        self.then(page, Reply::Confirm)
    }

    /// Declines the confirmation page `page`: the question fails as aborted.
    #[must_use]
    pub fn decline(self, page: &str) -> Self {
        self.then(page, Reply::Decline)
    }

    /// Lets the page `page` of a [`wait_for`](SetupContext::wait_for) wait until its work is
    /// done, as a user who does not touch it.
    #[must_use]
    pub fn wait(self, page: &str) -> Self {
        self.then(page, Reply::Wait)
    }

    /// Aborts the setup while the page `page` is shown: the question fails as aborted, and the
    /// abort signal of the setup fires.
    #[must_use]
    pub fn abort(self, page: &str) -> Self {
        self.then(page, Reply::Abort)
    }

    /// A reconfiguration instead of a first setup, see [`SetupContext::reconfigure`].
    #[must_use]
    pub fn reconfigure(mut self) -> Self {
        self.reconfigure = true;
        self
    }

    /// The values of the intro page, see [`SetupContext::values`].
    #[must_use]
    pub fn intro(mut self, values: InputValues) -> Self {
        self.intro = values;
        self
    }

    /// The values the user entered before a conversation, see [`SetupUi::answers`].
    #[must_use]
    pub fn answers(mut self, values: InputValues) -> Self {
        self.answers = values;
        self
    }

    /// The language of the user, such as `de`.
    #[must_use]
    pub fn language(mut self, language: impl Into<String>) -> Self {
        self.language = Some(language.into());
        self
    }

    /// The user chose the advanced setup, see [`SetupUi::expert`] and [`Search::expert`].
    #[must_use]
    pub fn expert(mut self) -> Self {
        self.expert = true;
        self
    }

    /// The texts of [`SetupUi::text`]: the catalog over the one of the library, as
    /// [`DeviceSetupFlow::with_texts`](super::DeviceSetupFlow::with_texts) lays them.
    #[must_use]
    pub fn texts(mut self, texts: &Catalog) -> Self {
        self.texts = Some(texts.over(&Catalog::library()));
        self
    }

    /// A context whose pages the script answers.
    pub fn context(&self) -> SetupContext {
        // The script answers the pages: neither an engine nor answers of a Remote.
        let (engine, _) = mpsc::channel(1);
        let (_, replies) = mpsc::channel(1);
        let request = SetupRequest {
            reconfigure: self.reconfigure,
            values: self.intro.clone(),
            language: self.language.clone(),
            page_delay: Duration::ZERO,
        };
        SetupContext {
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
                answered: Mutex::new(Instant::now()),
            }),
            aborted: CancellationToken::new(),
            script: Some(self.state.clone()),
            waiting: false,
        }
    }

    /// The pages of a conversation, answered by the script, with the
    /// [answers](Self::answers) given before it.
    pub fn ui(&self) -> SetupUi {
        let texts = self.texts.clone().unwrap_or_else(Catalog::library);
        let mut ui = SetupUi::new(self.context(), texts);
        ui.start(self.answers.clone(), self.expert);
        ui
    }

    /// The search of the normal path, with the values of the pre-search page: it has no
    /// address, also with a field `address` of the driver.
    pub fn search(&self, values: InputValues) -> Search {
        Search::new(&self.context(), values, None, self.expert)
    }

    /// The search of the address page of the advanced setup: the address the user entered,
    /// and the values of the driver's fields on that page.
    pub fn address_search(&self, address: &str, values: InputValues) -> Search {
        Search::new(&self.context(), values, Some(address), self.expert)
    }

    /// The pages shown so far, in order.
    pub fn shown(&self) -> Vec<ShownPage> {
        lock(&self.state).shown.clone()
    }

    /// Whether every answer of the script was used.
    pub fn is_done(&self) -> bool {
        lock(&self.state).answers.is_empty()
    }
}

/// A page a [`SetupScript`] answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShownPage {
    id: Option<String>,
    title: String,
    error: Option<String>,
    confirmation: bool,
    fields: Vec<String>,
}

impl ShownPage {
    /// The id of the page, if it has one.
    pub fn id(&self) -> Option<&str> {
        self.id.as_deref()
    }

    /// The English title.
    pub fn title(&self) -> &str {
        &self.title
    }

    /// The English message the page was shown again with, if any.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Whether it is a confirmation page rather than a form.
    pub fn is_confirmation(&self) -> bool {
        self.confirmation
    }

    /// The ids of the fields of a form, in their order.
    pub fn fields(&self) -> &[String] {
        &self.fields
    }
}

fn lock(state: &Mutex<State>) -> std::sync::MutexGuard<'_, State> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

fn english(text: &Text) -> String {
    text.get("en").unwrap_or_default().to_owned()
}

/// The answer of the script to a page, which it records.
///
/// # Panics
///
/// If the script has no answer for the page, or one of the wrong kind.
pub(super) async fn answer(
    state: &Mutex<State>,
    page: &Page,
    invalid: Option<&Text>,
    waiting: bool,
    aborted: &CancellationToken,
) -> Result<UserData, SetupError> {
    if aborted.is_cancelled() {
        return Err(SetupError::aborted());
    }
    let shown = match page {
        Page::Input(form) => ShownPage {
            id: form.page_id().map(str::to_owned),
            title: english(form.title()),
            error: invalid.map(english),
            confirmation: false,
            fields: form.field_ids(),
        },
        Page::Confirmation(confirmation) => ShownPage {
            id: confirmation.page_id().map(str::to_owned),
            title: english(confirmation.title()),
            error: invalid.map(english),
            confirmation: true,
            fields: Vec::new(),
        },
    };
    let name = shown.id.clone().unwrap_or_else(|| shown.title.clone());
    let reply = {
        let mut state = lock(state);
        state.shown.push(shown.clone());
        let Some((expected, reply)) = state.answers.pop_front() else {
            drop(state);
            panic!("the setup script has no answer for the page `{name}`: {shown:?}");
        };
        if expected != name && Some(expected.as_str()) != shown.id.as_deref() {
            drop(state);
            panic!(
                "the setup script expected the page `{expected}`, the flow showed `{name}`: {shown:?}"
            );
        }
        reply
    };
    match reply {
        Reply::Values(values) if !shown.confirmation => Ok(UserData::Input(values)),
        Reply::Confirm if shown.confirmation => Ok(UserData::Confirm(true)),
        Reply::Decline if shown.confirmation => Ok(UserData::Confirm(false)),
        Reply::Wait if waiting => std::future::pending().await,
        Reply::Abort => {
            aborted.cancel();
            Err(SetupError::aborted())
        }
        reply => panic!(
            "the setup script answers the page `{name}` with {reply:?}, which does not fit it: {shown:?}"
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::setup::{Confirmation, Field, Form, SetupErrorKind};

    fn pin() -> Form {
        Form::new("Pairing")
            .id("pin")
            .field(Field::text("pin", "PIN"))
    }

    #[tokio::test]
    async fn forms_are_answered_in_order_and_recorded() {
        let script = SetupScript::new()
            .answer("pin", [("pin", "0000")])
            .answer("pin", [("pin", "1234")])
            // A page without an id, by its English title.
            .answer("Name", [("name", "Hub")]);
        let mut ctx = script.context();
        assert_eq!(ctx.ask(pin()).await.unwrap().get("pin"), Some("0000"));
        let again = ctx.ask_again(pin(), "Wrong PIN").await.unwrap();
        assert_eq!(again.get("pin"), Some("1234"));
        let name = Form::new("Name").field(Field::text("name", "Name"));
        assert_eq!(ctx.ask(name).await.unwrap().get("name"), Some("Hub"));

        let shown = script.shown();
        assert_eq!(shown.len(), 3);
        assert_eq!(shown[0].id(), Some("pin"));
        assert_eq!(shown[0].title(), "Pairing");
        assert_eq!(shown[0].fields(), ["pin"]);
        assert_eq!(shown[0].error(), None);
        assert_eq!(shown[1].error(), Some("Wrong PIN"));
        assert_eq!(shown[2].id(), None);
        assert!(script.is_done());
    }

    #[tokio::test]
    async fn confirmations_are_confirmed_declined_or_waited_on() {
        let script = SetupScript::new()
            .confirm("press")
            .decline("press")
            .wait("link");
        let mut ctx = script.context();
        let press = || Confirmation::new("Press the button").id("press");
        ctx.confirm(press()).await.unwrap();
        let declined = ctx.confirm(press()).await.unwrap_err();
        assert_eq!(declined.kind(), SetupErrorKind::Aborted);
        let link = Confirmation::new("Link").id("link");
        let work = async {
            tokio::task::yield_now().await;
            7
        };
        assert_eq!(ctx.wait_for(link, work).await.unwrap(), 7);
        assert!(script.shown().iter().all(ShownPage::is_confirmation));
        assert!(script.is_done());
    }

    #[tokio::test]
    async fn an_abort_fails_the_question_and_fires_the_signal() {
        let script = SetupScript::new().abort("pin");
        let mut ctx = script.context();
        let signal = ctx.abort_signal();
        let error = ctx.ask(pin()).await.unwrap_err();
        assert_eq!(error.kind(), SetupErrorKind::Aborted);
        assert!(signal.is_aborted());
        // The next question fails at once, without an answer of the script.
        assert!(ctx.ask(pin()).await.is_err());
        assert_eq!(script.shown().len(), 1);
    }

    #[tokio::test]
    #[should_panic(expected = "expected the page `name`, the flow showed `pin`")]
    async fn an_unexpected_page_fails_the_test() {
        let script = SetupScript::new().answer("name", [("name", "Hub")]);
        let _ = script.context().ask(pin()).await;
    }

    #[tokio::test]
    #[should_panic(expected = "no answer for the page `pin`")]
    async fn a_page_after_the_last_answer_fails_the_test() {
        let _ = SetupScript::new().context().ask(pin()).await;
    }

    #[tokio::test]
    #[should_panic(expected = "which does not fit it")]
    async fn values_for_a_confirmation_fail_the_test() {
        let script = SetupScript::new().answer("press", [("x", "y")]);
        let page = Confirmation::new("Press").id("press");
        let _ = script.context().confirm(page).await;
    }

    #[test]
    fn the_setup_the_driver_sees() {
        let first: InputValues = [("token", "abc")].into_iter().collect();
        let answers: InputValues = [("volume", "true")].into_iter().collect();
        let script = SetupScript::new()
            .reconfigure()
            .intro(first)
            .answers(answers)
            .language("de")
            .expert();
        let ctx = script.context();
        assert!(ctx.reconfigure());
        assert_eq!(ctx.values().get("token"), Some("abc"));
        assert_eq!(ctx.language(), Some("de"));

        let ui = script.ui();
        assert!(ui.expert());
        assert!(ui.answers().checked("volume"));

        let search = script.address_search(" 10.0.0.5 ", InputValues::default());
        assert_eq!(search.address(), Some("10.0.0.5"));
        // A field `address` of the pre-search page is the driver's own.
        let values: InputValues = [("address", "10.0.0.6")].into_iter().collect();
        let search = script.search(values);
        assert_eq!(search.address(), None);
        assert_eq!(search.values().get("address"), Some("10.0.0.6"));
        assert!(search.expert());
        // The values of the intro page are in the search as well.
        assert_eq!(search.values().get("token"), Some("abc"));
    }
}
