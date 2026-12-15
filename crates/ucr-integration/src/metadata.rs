//! The metadata that describes a driver to the Remote.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::setup::{Field, Form};
use crate::{Error, Text};

/// What the driver is: its id, name, version and the other fields of `driver.json`.
///
/// The Remote reads the metadata when the driver is registered and shows it to the user. Most
/// drivers keep it in a `driver.json` file, which is also what the Remote reads when the driver
/// is installed on the device, and compile the file in:
///
/// ```
/// use ucr_integration::DriverMetadata;
///
/// # let json = r#"{ "driver_id": "example", "name": { "en": "Example" }, "version": "1.0.0" }"#;
/// # /*
/// let json = include_str!("../driver.json");
/// # */
/// let metadata = DriverMetadata::from_json(json)?;
/// assert_eq!(metadata.driver_id(), "example");
/// # Ok::<(), ucr_integration::Error>(())
/// ```
///
/// It can also be built in code:
///
/// ```
/// use ucr_integration::{Developer, DriverMetadata, Text};
///
/// let metadata = DriverMetadata::new("example", Text::en("Example").with("de", "Beispiel"), "1.0.0")?
///     .with_icon("uc:integration")
///     .with_developer(Developer::named("Example Ltd").with_url("https://example.com"));
/// # Ok::<(), ucr_integration::Error>(())
/// ```
///
/// Fields of `driver.json` this type has no method for, such as `setup_data_schema`, are kept
/// and sent to the Remote unchanged.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DriverMetadata {
    driver_id: String,
    name: Text,
    version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    min_core_api: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    description: Option<Text>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    developer: Option<Developer>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    home_page: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    release_date: Option<String>,
    // Where the driver listens. Part of driver.json, not of the metadata sent to the Remote.
    #[serde(default, skip_serializing)]
    port: Option<u16>,
    #[serde(flatten)]
    extra: Map<String, Value>,
}

/// The longest version in the `driver.json` of an install archive, in characters.
const ARCHIVE_VERSION: usize = 20;
/// The longest version of a driver, in characters, as for other versions in the Core API:
/// room for a local build such as `0.0.4-pre04-31-g7e804a1-dirty` from `git describe`.
const MAX_VERSION: usize = 40;

impl DriverMetadata {
    /// Creates the metadata from its required fields.
    ///
    /// `driver_id` identifies the driver and must be unique among the drivers of a Remote.
    /// The version may have up to 40 characters, see [`with_version`](Self::with_version).
    ///
    /// # Errors
    ///
    /// [`Error::InvalidMetadata`] if `driver_id` or `name` is empty.
    pub fn new(
        driver_id: impl Into<String>,
        name: impl Into<Text>,
        version: impl Into<String>,
    ) -> Result<Self, Error> {
        Self {
            driver_id: driver_id.into(),
            name: name.into(),
            version: version.into(),
            min_core_api: None,
            icon: None,
            description: None,
            developer: None,
            home_page: None,
            release_date: None,
            port: None,
            extra: Map::new(),
        }
        .validated()
    }

    /// Creates the metadata from the text of a `driver.json` file.
    ///
    /// `driver_id`, `name` and `version` are required. `version` may be an empty string if the
    /// driver sets it with [`with_version`](Self::with_version), for example from the version of
    /// its crate.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidMetadata`] if the text is not valid JSON, a required field is missing, or
    /// `driver_id` or `name` is empty. The error names the field.
    pub fn from_json(json: &str) -> Result<Self, Error> {
        serde_json::from_str::<Self>(json)
            .map_err(|e| Error::InvalidMetadata(e.to_string()))?
            .validated()
    }

    /// Checks what can only be checked once the driver is complete: the version may be set
    /// after the metadata was read, and texts may be added.
    pub(crate) fn check(&self) -> Result<(), Error> {
        if self.version.is_empty() {
            return Err(Error::InvalidMetadata("`version` is empty".into()));
        }
        // A version from `git describe` of a local build is often longer than the 20
        // characters of the install archive, which a running driver does not need.
        if self.version.chars().count() > ARCHIVE_VERSION {
            tracing::warn!(
                version = self.version,
                "the version is longer than {ARCHIVE_VERSION} characters: fine for a driver that runs on its own, too long for the driver.json of an install archive"
            );
        }
        // The lengths the Integration API states, in characters.
        let developer = self.developer.as_ref();
        let lengths = [
            ("version", Some(&self.version), MAX_VERSION),
            ("min_core_api", self.min_core_api.as_ref(), 20),
            ("icon", self.icon.as_ref(), 255),
            ("home_page", self.home_page.as_ref(), 255),
            (
                "developer.name",
                developer.and_then(|d| d.name.as_ref()),
                50,
            ),
            ("developer.url", developer.and_then(|d| d.url.as_ref()), 255),
            (
                "developer.email",
                developer.and_then(|d| d.email.as_ref()),
                100,
            ),
        ];
        for (field, text, max) in lengths {
            if text.is_some_and(|text| text.chars().count() > max) {
                let problem = format!("`{field}` is longer than {max} characters");
                return Err(Error::InvalidMetadata(problem));
            }
        }
        if let Some(date) = &self.release_date
            && !is_date(date)
        {
            let problem = format!("`release_date` is `{date}`, not a date such as `2026-12-31`");
            return Err(Error::InvalidMetadata(problem));
        }
        let texts = [
            ("name", Some(&self.name)),
            ("description", self.description.as_ref()),
        ];
        for (field, text) in texts {
            if let Some(key) = text.and_then(Text::invalid_language) {
                let problem = format!(
                    "`{field}` has the language key `{key}`; a key must be a language code such as `en` or `de_CH`"
                );
                return Err(Error::InvalidMetadata(problem));
            }
        }
        Ok(())
    }

    fn validated(self) -> Result<Self, Error> {
        if self.driver_id.is_empty() {
            return Err(Error::InvalidMetadata("`driver_id` is empty".into()));
        }
        if self.name.is_empty() {
            return Err(Error::InvalidMetadata("`name` is empty".into()));
        }
        Ok(self)
    }

    /// The id of the driver.
    pub fn driver_id(&self) -> &str {
        &self.driver_id
    }

    /// The name of the driver.
    pub fn name(&self) -> &Text {
        &self.name
    }

    /// The version of the driver.
    pub fn version(&self) -> &str {
        &self.version
    }

    /// The port the driver listens on, if the metadata names one.
    pub fn port(&self) -> Option<u16> {
        self.port
    }

    /// The name of the developer, for the mDNS advertisement.
    #[cfg_attr(not(feature = "mdns"), allow(dead_code))]
    pub(crate) fn developer_name(&self) -> Option<&str> {
        self.developer.as_ref()?.name.as_deref()
    }

    /// Sets the version of the driver. [SemVer](https://semver.org/) is preferred.
    ///
    /// Up to 40 characters, so that a local build can use a version from `git describe`, such
    /// as `0.0.4-pre04-31-g7e804a1-dirty`; a longer one stops the driver at `bind`. The
    /// `driver.json` of an install archive allows only 20 characters: a driver logs a warning
    /// at `bind` for a version over 20.
    #[must_use]
    pub fn with_version(mut self, version: impl Into<String>) -> Self {
        self.version = version.into();
        self
    }

    /// Sets the oldest Core API version of the Remote the driver works with.
    #[must_use]
    pub fn with_min_core_api(mut self, version: impl Into<String>) -> Self {
        self.min_core_api = Some(version.into());
        self
    }

    /// Sets the icon of the driver, for example `uc:integration`.
    #[must_use]
    pub fn with_icon(mut self, icon: impl Into<String>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    /// Sets the description shown to the user.
    #[must_use]
    pub fn with_description(mut self, description: impl Into<Text>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Sets who develops the driver.
    #[must_use]
    pub fn with_developer(mut self, developer: Developer) -> Self {
        self.developer = Some(developer);
        self
    }

    /// Sets the address of a web page with more information.
    #[must_use]
    pub fn with_home_page(mut self, url: impl Into<String>) -> Self {
        self.home_page = Some(url.into());
        self
    }

    /// Sets the release date of this version, as `YYYY-MM-DD`. Another text fails when the driver
    /// is bound.
    #[must_use]
    pub fn with_release_date(mut self, date: impl Into<String>) -> Self {
        self.release_date = Some(date.into());
        self
    }

    /// Sets the first page of the setup, which the Remote shows before it starts the
    /// [`SetupFlow`](crate::setup::SetupFlow). The flow reads its values with
    /// [`SetupContext::values`](crate::setup::SetupContext::values).
    ///
    /// Make it a static page with label fields: what the driver does and what the user needs
    /// for the setup. The Remote keeps the page and reads it again only when the version of the
    /// driver changes, so a page built from the state of the driver soon shows old values.
    /// Pages that depend on the state belong in the flow.
    ///
    /// A driver with a setup flow but without this page gets a page of the library that only
    /// says how to start the setup: the Remote starts a setup flow only for a driver with a
    /// first page.
    #[must_use]
    pub fn with_setup_form(mut self, form: Form) -> Self {
        let page = serde_json::to_value(form.to_wire()).expect("a page serializes to JSON");
        self.extra.insert("setup_data_schema".to_owned(), page);
        self
    }

    /// Whether the metadata has a first page of the setup.
    pub(crate) fn has_setup_form(&self) -> bool {
        self.extra.contains_key("setup_data_schema")
    }

    /// The first page of the setup for a driver that gives none: a title and a note that
    /// says how to start the setup, from the catalog of the library, and the fields of the
    /// setup flow.
    pub(crate) fn with_default_setup_form(self, fields: Vec<Field>) -> Self {
        let texts = crate::i18n::Catalog::library();
        let note = Field::label(
            "info",
            texts.text("setup.start.title"),
            texts.text("setup.start.text"),
        );
        let mut form = Form::new(texts.text("setup.start.title")).field(note);
        for field in fields {
            form = form.field(field);
        }
        self.with_setup_form(form)
    }

    /// Sets the port the driver listens on unless another address is configured.
    #[must_use]
    pub fn with_port(mut self, port: u16) -> Self {
        self.port = Some(port);
        self
    }
}

/// Who develops a driver. Every field is optional.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Developer {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    email: Option<String>,
}

impl Developer {
    /// A developer with a name.
    pub fn named(name: impl Into<String>) -> Self {
        Self {
            name: Some(name.into()),
            ..Self::default()
        }
    }

    /// Sets the home page of the developer.
    #[must_use]
    pub fn with_url(mut self, url: impl Into<String>) -> Self {
        self.url = Some(url.into());
        self
    }

    /// Sets the contact email address of the developer.
    #[must_use]
    pub fn with_email(mut self, email: impl Into<String>) -> Self {
        self.email = Some(email.into());
        self
    }
}

/// Whether a text is a date of the calendar as `YYYY-MM-DD`, the `date` format of the
/// Integration API.
fn is_date(text: &str) -> bool {
    let bytes = text.as_bytes();
    let digits = |range: std::ops::Range<usize>| {
        bytes[range.clone()]
            .iter()
            .all(u8::is_ascii_digit)
            .then(|| text[range].parse::<u32>().ok())?
    };
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return false;
    }
    let (Some(year), Some(month), Some(day)) = (digits(0..4), digits(5..7), digits(8..10)) else {
        return false;
    };
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    (1..=days).contains(&day)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const DRIVER_JSON: &str = r#"{
        "driver_id": "hello",
        "version": "0.0.1",
        "min_core_api": "0.20.0",
        "name": { "en": "Hello", "de": "Hallo" },
        "icon": "uc:integration",
        "description": { "en": "An example." },
        "port": 9080,
        "developer": { "name": "Example Ltd", "email": "dev@example.com", "url": "https://example.com" },
        "home_page": "https://example.com",
        "release_date": "2026-12-11",
        "features": [{ "name": "auth.external_tokens", "required": false }],
        "setup_data_schema": { "title": { "en": "Settings" }, "settings": [] }
    }"#;

    fn invalid(result: Result<DriverMetadata, Error>) -> String {
        match result {
            Err(Error::InvalidMetadata(text)) => text,
            other => panic!("expected InvalidMetadata, got {other:?}"),
        }
    }

    #[test]
    fn a_complete_driver_json_is_read() {
        let metadata = DriverMetadata::from_json(DRIVER_JSON).unwrap();
        assert_eq!(metadata.driver_id(), "hello");
        assert_eq!(metadata.name().get("de"), Some("Hallo"));
        assert_eq!(metadata.version(), "0.0.1");
        assert_eq!(metadata.port(), Some(9080));
    }

    #[test]
    fn a_missing_required_field_is_named() {
        for field in ["driver_id", "name", "version"] {
            let mut json: Value = serde_json::from_str(DRIVER_JSON).unwrap();
            json.as_object_mut().unwrap().remove(field);
            let text = invalid(DriverMetadata::from_json(&json.to_string()));
            assert!(text.contains(field), "{text} does not name {field}");
        }
    }

    #[test]
    fn empty_id_or_name_is_rejected() {
        let text = invalid(DriverMetadata::new("", "Name", "1.0.0"));
        assert!(text.contains("driver_id"), "{text}");
        let text = invalid(DriverMetadata::new("id", Text::default(), "1.0.0"));
        assert!(text.contains("name"), "{text}");
        let text = invalid(DriverMetadata::from_json(
            r#"{ "driver_id": "", "name": { "en": "x" }, "version": "1" }"#,
        ));
        assert!(text.contains("driver_id"), "{text}");
    }

    #[test]
    fn not_json_is_rejected() {
        invalid(DriverMetadata::from_json("driver"));
    }

    #[test]
    fn an_empty_version_can_be_set_later() {
        let metadata = DriverMetadata::from_json(
            r#"{ "driver_id": "hello", "name": { "en": "Hello" }, "version": "" }"#,
        )
        .unwrap()
        .with_version("1.2.3");
        assert_eq!(metadata.version(), "1.2.3");
    }

    #[test]
    fn lengths_and_the_release_date_are_checked() {
        let metadata = || DriverMetadata::from_json(DRIVER_JSON).unwrap();
        assert!(metadata().check().is_ok());
        let problem = |metadata: DriverMetadata| match metadata.check() {
            Err(Error::InvalidMetadata(text)) => text,
            other => panic!("expected InvalidMetadata, got {other:?}"),
        };
        assert!(problem(metadata().with_version("1".repeat(41))).contains("`version`"));
        // A local build: longer than an install archive allows, with a warning.
        let local = "0.0.4-pre04-31-g7e804a1-dirty";
        assert!(metadata().with_version(local).check().is_ok());
        assert!(metadata().with_version("1".repeat(40)).check().is_ok());
        assert!(problem(metadata().with_min_core_api("1".repeat(21))).contains("min_core_api"));
        assert!(problem(metadata().with_home_page("h".repeat(256))).contains("home_page"));
        assert!(problem(metadata().with_icon("i".repeat(256))).contains("icon"));
        let developer = Developer::named("n".repeat(51));
        assert!(problem(metadata().with_developer(developer)).contains("developer.name"));
        assert!(metadata().with_version("1".repeat(20)).check().is_ok());

        for date in ["2028-02-29", "2026-12-31", "2000-02-29"] {
            assert!(metadata().with_release_date(date).check().is_ok(), "{date}");
        }
        for date in [
            "2026-2-1",
            "2026-13-01",
            "2026-02-29",
            "1900-02-29",
            "26-12-11",
            "2026/12/11",
            "２０２６-12-11",
        ] {
            let text = problem(metadata().with_release_date(date));
            assert!(text.contains("release_date"), "{date}: {text}");
        }
    }

    #[test]
    fn unknown_keys_are_kept_and_the_port_is_not_serialized() {
        let metadata = DriverMetadata::from_json(DRIVER_JSON).unwrap();
        let json = serde_json::to_value(&metadata).unwrap();

        let mut expected: Value = serde_json::from_str(DRIVER_JSON).unwrap();
        expected.as_object_mut().unwrap().remove("port");
        assert_eq!(json, expected);
    }

    #[test]
    fn the_setup_form_is_the_setup_data_schema() {
        use crate::setup::{Field, Form};

        let form = Form::new("Settings").field(Field::text("address", "IP address"));
        let metadata = DriverMetadata::new("hello", "Hello", "1.0.0")
            .unwrap()
            .with_setup_form(form);
        assert_eq!(
            serde_json::to_value(&metadata).unwrap()["setup_data_schema"],
            json!({
                "title": { "en": "Settings" },
                "settings": [
                    { "id": "address", "label": { "en": "IP address" }, "field": { "text": {} } }
                ]
            })
        );
    }

    #[test]
    fn built_in_code() {
        let metadata = DriverMetadata::new("hello", "Hello", "1.0.0")
            .unwrap()
            .with_min_core_api("0.20.0")
            .with_icon("uc:integration")
            .with_description("An example.")
            .with_developer(
                Developer::named("Example Ltd")
                    .with_url("https://example.com")
                    .with_email("dev@example.com"),
            )
            .with_home_page("https://example.com")
            .with_release_date("2026-12-11")
            .with_port(9080);

        assert_eq!(metadata.port(), Some(9080));
        assert_eq!(
            serde_json::to_value(&metadata).unwrap(),
            json!({
                "driver_id": "hello",
                "name": { "en": "Hello" },
                "version": "1.0.0",
                "min_core_api": "0.20.0",
                "icon": "uc:integration",
                "description": { "en": "An example." },
                "developer": { "name": "Example Ltd", "url": "https://example.com", "email": "dev@example.com" },
                "home_page": "https://example.com",
                "release_date": "2026-12-11"
            })
        );
    }
}
