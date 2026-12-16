//! A setup run by the simulator: start it, answer its pages, wait for its result.

use serde_json::{Value, json};

use crate::{RemoteSimulator, SimulatorError};

impl RemoteSimulator {
    /// Starts the setup of the driver, as the Remote does after its intro page, and returns
    /// the session to answer the pages. `intro` are the values of that intro page,
    /// such as `json!({ "token": "abc" })`, or `json!({})`.
    ///
    /// ```no_run
    /// use serde_json::json;
    /// use ucr_integration_testing::{RemoteSimulator, SetupResult};
    ///
    /// # async fn example(remote: &mut RemoteSimulator) -> Result<(), ucr_integration_testing::SimulatorError> {
    /// // The advanced setup of the standard flow, with the address of the device.
    /// let mut setup = remote.start_setup(false, json!({ "uc.expert": "true" })).await?;
    /// setup.expect_page("Advanced setup").await?;
    /// setup.answer(json!({ "uc.mode": "address" })).await?;
    /// setup.expect_page("Address of the device").await?;
    /// setup.answer(json!({ "uc.address": "10.0.0.5" })).await?;
    /// let pin = setup.expect_page("Pairing").await?;
    /// assert_eq!(pin.field_ids(), ["pin"]);
    /// setup.answer(json!({ "pin": "1234" })).await?;
    /// assert_eq!(setup.expect_result().await?, SetupResult::Completed);
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// [`SimulatorError::Unexpected`] if the driver refuses the setup or does not report that
    /// it started, and the errors of [`request`](Self::request).
    pub async fn start_setup(
        &mut self,
        reconfigure: bool,
        intro: Value,
    ) -> Result<SetupSession<'_>, SimulatorError> {
        let data = json!({ "reconfigure": reconfigure, "setup_data": intro });
        let response = self.request("setup_driver", Some(data)).await?;
        if response["code"] != 200 {
            return Err(SimulatorError::Unexpected(format!(
                "the driver refused the setup: {response}"
            )));
        }
        let mut session = SetupSession { remote: self };
        let started = session.event().await?;
        if started["state"] != "SETUP" {
            return Err(SimulatorError::Unexpected(format!(
                "the setup did not start: {started}"
            )));
        }
        Ok(session)
    }
}

/// A running setup of the driver, started with [`RemoteSimulator::start_setup`].
///
/// [`next`](Self::next) returns the next page or the result; progress reports of the driver
/// are passed over. [`expect_page`](Self::expect_page) and
/// [`expect_result`](Self::expect_result) check what comes. The page ids of the driver are
/// not sent to the Remote, so a page is known by its English title.
#[derive(Debug)]
pub struct SetupSession<'a> {
    remote: &'a mut RemoteSimulator,
}

impl SetupSession<'_> {
    /// The next `driver_setup_change` event.
    async fn event(&mut self) -> Result<Value, SimulatorError> {
        let event = self.remote.expect_event("driver_setup_change").await?;
        Ok(event["msg_data"].clone())
    }

    /// Returns the next page, or the result if the setup ended.
    ///
    /// # Errors
    ///
    /// [`SimulatorError::Timeout`] if neither arrives in time, and the other errors of
    /// [`RemoteSimulator::expect_event`].
    pub async fn next(&mut self) -> Result<SetupStep, SimulatorError> {
        loop {
            let event = self.event().await?;
            if event["event_type"] == "STOP" {
                return Ok(SetupStep::Done(match event["state"].as_str() {
                    Some("OK") => SetupResult::Completed,
                    _ => SetupResult::Failed(event["error"].as_str().unwrap_or("OTHER").to_owned()),
                }));
            }
            if event["state"] == "WAIT_USER_ACTION" {
                return Ok(SetupStep::Page(SetupPage(event)));
            }
            // A progress report while the driver works.
        }
    }

    /// Returns the next page and checks its English title.
    ///
    /// # Errors
    ///
    /// [`SimulatorError::Unexpected`] if the setup ended or another page came, and the errors
    /// of [`next`](Self::next).
    pub async fn expect_page(&mut self, title: &str) -> Result<SetupPage, SimulatorError> {
        match self.next().await? {
            SetupStep::Page(page) if page.title() == title => Ok(page),
            SetupStep::Page(page) => Err(SimulatorError::Unexpected(format!(
                "the page `{}` instead of `{title}`: {}",
                page.title(),
                page.0
            ))),
            SetupStep::Done(result) => Err(SimulatorError::Unexpected(format!(
                "the setup ended with {result:?} instead of the page `{title}`"
            ))),
        }
    }

    /// Returns the result of the setup.
    ///
    /// # Errors
    ///
    /// [`SimulatorError::Unexpected`] if a page came instead, and the errors of
    /// [`next`](Self::next).
    pub async fn expect_result(&mut self) -> Result<SetupResult, SimulatorError> {
        match self.next().await? {
            SetupStep::Done(result) => Ok(result),
            SetupStep::Page(page) => Err(SimulatorError::Unexpected(format!(
                "the page `{}` instead of the result: {}",
                page.title(),
                page.0
            ))),
        }
    }

    /// Answers a form with these values by field id, such as `json!({ "pin": "1234" })`.
    /// Values are sent as the Remote sends them: give numbers and checkboxes as strings.
    ///
    /// # Errors
    ///
    /// [`SimulatorError::Unexpected`] if the driver refuses the answer, and the errors of
    /// [`RemoteSimulator::request`].
    pub async fn answer(&mut self, values: Value) -> Result<(), SimulatorError> {
        self.user_data(json!({ "input_values": values })).await
    }

    /// Continues on a confirmation page.
    ///
    /// # Errors
    ///
    /// As [`answer`](Self::answer).
    pub async fn confirm(&mut self) -> Result<(), SimulatorError> {
        self.user_data(json!({ "confirm": true })).await
    }

    /// Declines a confirmation page.
    ///
    /// # Errors
    ///
    /// As [`answer`](Self::answer).
    pub async fn decline(&mut self) -> Result<(), SimulatorError> {
        self.user_data(json!({ "confirm": false })).await
    }

    /// Aborts the setup, as the user does on the Remote.
    ///
    /// # Errors
    ///
    /// The errors of [`RemoteSimulator::send_event`].
    pub async fn abort(&mut self) -> Result<(), SimulatorError> {
        let data = json!({ "error": "NONE" });
        self.remote
            .send_event("abort_driver_setup", Some(data))
            .await
    }

    async fn user_data(&mut self, data: Value) -> Result<(), SimulatorError> {
        let response = self
            .remote
            .request("set_driver_user_data", Some(data))
            .await?;
        if response["code"] != 200 {
            return Err(SimulatorError::Unexpected(format!(
                "the driver refused the answer: {response}"
            )));
        }
        Ok(())
    }
}

/// What came next in a [`SetupSession`].
#[derive(Debug, Clone, PartialEq)]
pub enum SetupStep {
    /// A page for the user.
    Page(SetupPage),
    /// The setup ended.
    Done(SetupResult),
}

/// How a setup ended.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum SetupResult {
    /// The setup is complete.
    Completed,
    /// The setup failed with this error of the Integration API, such as `NOT_FOUND`,
    /// `AUTHORIZATION_ERROR`, `TIMEOUT` or `OTHER`.
    Failed(String),
}

/// A page of a [`SetupSession`]: a form or a confirmation.
#[derive(Debug, Clone, PartialEq)]
pub struct SetupPage(Value);

impl SetupPage {
    /// The page: the `input` or the `confirmation` of `require_user_action`.
    fn page(&self) -> &Value {
        let action = &self.0["require_user_action"];
        match action.get("confirmation") {
            Some(confirmation) => confirmation,
            None => &action["input"],
        }
    }

    /// The English title.
    pub fn title(&self) -> &str {
        self.page()["title"]["en"].as_str().unwrap_or_default()
    }

    /// Whether it is a confirmation page rather than a form.
    pub fn is_confirmation(&self) -> bool {
        self.0["require_user_action"].get("confirmation").is_some()
    }

    /// The ids of the fields of a form, in their order.
    pub fn field_ids(&self) -> Vec<&str> {
        self.fields()
            .filter_map(|field| field["id"].as_str())
            .collect()
    }

    /// The field with this id, as on the wire, such as
    /// `{"id": "pin", "label": {…}, "field": {"text": {…}}}`.
    pub fn field(&self, id: &str) -> Option<&Value> {
        self.fields().find(|field| field["id"] == id)
    }

    /// The ids of the items of the dropdown with this id; empty for another field.
    pub fn items(&self, id: &str) -> Vec<&str> {
        let items = self
            .field(id)
            .and_then(|f| f["field"]["dropdown"]["items"].as_array());
        let ids = items.into_iter().flatten();
        ids.filter_map(|item| item["id"].as_str()).collect()
    }

    /// The error the page was shown again with, such as `INVALID_INPUT`.
    pub fn error(&self) -> Option<&str> {
        self.0["error"].as_str()
    }

    /// The English message of that error.
    pub fn error_message(&self) -> Option<&str> {
        self.0["error_message"]["en"].as_str()
    }

    /// The `driver_setup_change` data as on the wire.
    pub fn raw(&self) -> &Value {
        &self.0
    }

    fn fields(&self) -> impl Iterator<Item = &Value> {
        self.page()["settings"].as_array().into_iter().flatten()
    }
}
