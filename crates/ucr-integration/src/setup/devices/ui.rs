//! What the standard flow gives the driver: the search, the pages of a conversation and the
//! own actions of the menu.

use std::collections::HashMap;
use std::future::Future;

use tracing::error;

use super::super::{Confirmation, Form, InputValues, SetupContext, SetupError};
use crate::Text;
use crate::discovery::Discovery;
use crate::i18n::{Args, Catalog};

/// What the user entered on the search page, for [`DeviceSetup::discover`](super::DeviceSetup::discover).
pub struct Search {
    address: Option<String>,
    values: InputValues,
    discovery: Discovery,
    language: Option<String>,
    expert: bool,
}

impl std::fmt::Debug for Search {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // No values: the address may tell where the user lives.
        f.debug_struct("Search")
            .field("values", &self.values)
            .finish_non_exhaustive()
    }
}

impl Search {
    /// The search with the values of the search page, or without a search page none. The
    /// values of the first page come first.
    pub(super) fn new(ctx: &SetupContext, values: InputValues, expert: bool) -> Self {
        let address = values.get("address").unwrap_or_default().trim();
        Self {
            address: (!address.is_empty()).then(|| address.to_owned()),
            values: merged(ctx.values(), &values),
            discovery: ctx.discovery(),
            language: ctx.language().map(str::to_owned),
            expert,
        }
    }

    /// Whether the user chose the enhanced options, see
    /// [`DeviceSetupFlow::with_expert_options`](super::DeviceSetupFlow::with_expert_options).
    pub fn expert(&self) -> bool {
        self.expert
    }

    /// The address the user entered, without spaces around it, or `None` if the user left it
    /// empty: then search the network. Always `None` without a search page.
    pub fn address(&self) -> Option<&str> {
        self.address.as_deref()
    }

    /// All values of the search page, those of the fields added with
    /// [`DeviceSetupFlow::search_field`](super::DeviceSetupFlow::search_field) included, and
    /// of the first page, which the Remote shows from the driver metadata (see
    /// [`SetupContext::values`]). A value of the search page wins over one of the first page
    /// with the same id.
    pub fn values(&self) -> &InputValues {
        &self.values
    }

    /// Discovery, to search the network. See [`discovery`](crate::discovery).
    pub fn discovery(&self) -> Discovery {
        self.discovery.clone()
    }

    /// The language of the user, for example `en` or `de_CH`, if the Remote told it.
    pub fn language(&self) -> Option<&str> {
        self.language.as_deref()
    }
}

/// The pages of a conversation: [`DeviceSetup::pair`](super::DeviceSetup::pair) and
/// [`DeviceSetup::action`](super::DeviceSetup::action) show pages through it, and do nothing
/// else with the setup. The standard flow stores the device they return.
///
/// The questions fail as [aborted](super::super::SetupErrorKind::Aborted) when the setup is
/// aborted, as those of a [`SetupContext`] do, and are cancel safe as those are.
#[derive(Debug)]
pub struct SetupUi {
    /// The setup, lent to the driver for the conversation.
    pub(super) ctx: SetupContext,
    /// The texts of the driver laid over those of the library.
    texts: Catalog,
    /// The values of the search page and the choice page.
    answers: InputValues,
    /// The form asked last in this conversation.
    last_form: Option<Form>,
    /// Whether the user chose the enhanced options.
    expert: bool,
}

impl SetupUi {
    pub(super) fn new(ctx: SetupContext, texts: Catalog) -> Self {
        Self {
            ctx,
            texts,
            answers: InputValues::default(),
            last_form: None,
            expert: false,
        }
    }

    /// Starts a conversation with these answers: it has no form to ask again yet.
    pub(super) fn start(&mut self, answers: InputValues, expert: bool) {
        self.answers = answers;
        self.last_form = None;
        self.expert = expert;
    }

    /// Shows a form and waits for the values.
    ///
    /// # Errors
    ///
    /// A [`SetupError`] of the kind [`Aborted`](super::super::SetupErrorKind::Aborted) if the
    /// setup was aborted.
    pub async fn ask(&mut self, form: Form) -> Result<InputValues, SetupError> {
        self.last_form = Some(form.clone());
        self.ctx.ask(form).await
    }

    /// Shows the form of the last [`ask`](Self::ask) again, unchanged, with a message that says
    /// what was wrong, and waits for the new values. The Remote keeps the values the user
    /// entered: the form needs none.
    ///
    /// # Errors
    ///
    /// A [`SetupError`] of the kind [`Aborted`](super::super::SetupErrorKind::Aborted) if the
    /// setup was aborted, or of the kind [`Other`](super::super::SetupErrorKind::Other) if no
    /// form was asked before in this conversation.
    pub async fn ask_again(&mut self, message: impl Into<Text>) -> Result<InputValues, SetupError> {
        let Some(form) = self.last_form.clone() else {
            error!("a setup page is asked again, but no form was asked before");
            return Err(SetupError::other(self.texts.text("setup.error.unexpected")));
        };
        self.ctx.ask_again(form, message).await
    }

    /// Shows a confirmation page and waits until the user continues. To show it again with
    /// what went wrong, give it an [`error`](Confirmation::error).
    ///
    /// # Errors
    ///
    /// A [`SetupError`] of the kind [`Aborted`](super::super::SetupErrorKind::Aborted) if the
    /// user declined or the setup was aborted.
    pub async fn confirm(&mut self, page: Confirmation) -> Result<(), SetupError> {
        self.ctx.confirm(page).await
    }

    /// Shows a confirmation page while the work runs, and returns the value of the work when it
    /// is done, without waiting for the user. See [`SetupContext::wait_for`].
    ///
    /// # Errors
    ///
    /// A [`SetupError`] of the kind [`Aborted`](super::super::SetupErrorKind::Aborted) if the
    /// user declined or the setup was aborted. The work is dropped then.
    pub async fn wait_for<T>(
        &mut self,
        page: Confirmation,
        work: impl Future<Output = T> + Send,
    ) -> Result<T, SetupError> {
        self.ctx.wait_for(page, work).await
    }

    /// The values the user entered before the conversation: of the first page, which the
    /// Remote shows from the driver metadata (see [`SetupContext::values`]), of the search page
    /// and of the choice page, with the fields added with
    /// [`DeviceSetupFlow::search_field`](super::DeviceSetupFlow::search_field) and
    /// [`choice_field`](super::DeviceSetupFlow::choice_field). A value of a later page wins over
    /// one of an earlier page with the same id. In an action, the values of the first page.
    pub fn answers(&self) -> &InputValues {
        &self.answers
    }

    /// Whether the user chose the enhanced options, see
    /// [`DeviceSetupFlow::with_expert_options`](super::DeviceSetupFlow::with_expert_options):
    /// the conversation may ask for more.
    pub fn expert(&self) -> bool {
        self.expert
    }

    /// Discovery, to find devices in the network. See [`discovery`](crate::discovery).
    pub fn discovery(&self) -> Discovery {
        self.ctx.discovery()
    }

    /// The language of the user, for example `en` or `de_CH`, if the Remote told it.
    pub fn language(&self) -> Option<&str> {
        self.ctx.language()
    }

    /// The text of a key of the catalog given with
    /// [`DeviceSetupFlow::with_texts`](super::DeviceSetupFlow::with_texts), or else of the
    /// library, in every language that has it.
    pub fn text(&self, key: &str) -> Text {
        self.texts.text(key)
    }

    /// The text of a key as [`text`](Self::text) gives it, with the values of its parameters.
    pub fn format(&self, key: &str, args: &Args) -> Text {
        self.texts.format(key, args)
    }
}

/// What a settings page is built for, given to
/// [`DeviceSetup::settings_form`](super::DeviceSetup::settings_form).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettingsContext {
    pub(super) is_new: bool,
    pub(super) expert: bool,
}

impl SettingsContext {
    /// The context of a settings page in a test of a driver's `settings_form`.
    pub fn new(is_new: bool, expert: bool) -> Self {
        Self { is_new, expert }
    }

    /// `true` after the pairing, `false` when the user configures a device from the menu.
    pub fn is_new(&self) -> bool {
        self.is_new
    }

    /// Whether the user chose the enhanced options, see
    /// [`DeviceSetupFlow::with_expert_options`](super::DeviceSetupFlow::with_expert_options):
    /// the page may have more fields, or be shown only then.
    pub fn expert(&self) -> bool {
        self.expert
    }
}

/// The values of two pages as one. A value of the second page wins over one of the first
/// with the same id.
pub(super) fn merged(first: &InputValues, second: &InputValues) -> InputValues {
    let values = first.iter().chain(second.iter());
    let values: HashMap<String, String> = values
        .map(|(id, value)| (id.to_owned(), value.to_owned()))
        .collect();
    InputValues::new(values)
}

/// An own action of the driver in the menu of a later setup, run by
/// [`DeviceSetup::action`](super::DeviceSetup::action).
///
/// ```
/// use ucr_integration::setup::MenuAction;
///
/// let info = MenuAction::new("hub_info", "Show the hub information");
/// let repair = MenuAction::for_device("repair", "Pair a device again");
/// ```
#[derive(Debug, Clone)]
pub struct MenuAction {
    pub(super) id: String,
    pub(super) label: Text,
    pub(super) for_device: bool,
}

impl MenuAction {
    /// An action that needs no device, such as showing the information of a hub. The id is
    /// the value of the field `action`.
    pub fn new(id: impl Into<String>, label: impl Into<Text>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            for_device: false,
        }
    }

    /// An action for a configured device, such as pairing it again. After the menu, the user
    /// chooses the device on the device page, unless there is one. It is offered only when a
    /// device is configured.
    pub fn for_device(id: impl Into<String>, label: impl Into<Text>) -> Self {
        Self {
            for_device: true,
            ..Self::new(id, label)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values(pairs: &[(&str, &str)]) -> InputValues {
        let pairs = pairs
            .iter()
            .map(|(id, v)| ((*id).to_owned(), (*v).to_owned()));
        InputValues::new(pairs.collect())
    }

    #[test]
    fn the_answers_of_two_pages_are_merged() {
        let search = values(&[("address", ""), ("region", "eu")]);
        let choice = values(&[("choice", "2"), ("volume", "true"), ("region", "us")]);
        let answers = merged(&search, &choice);
        assert_eq!(answers.get("region"), Some("us"));
        assert!(answers.checked("volume"));
        assert_eq!(answers.iter().count(), 4);
    }

    #[test]
    fn a_menu_action_for_a_device() {
        let action = MenuAction::for_device("repair", "Pair again");
        assert_eq!(action.id, "repair");
        assert!(action.for_device);
        assert!(!MenuAction::new("info", "Info").for_device);
    }
}
