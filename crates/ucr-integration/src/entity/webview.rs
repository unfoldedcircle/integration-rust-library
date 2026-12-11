//! The web view entity.

use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::ui::PhysicalButton;
use super::{CommandError, Entity, EntityKind, STATE, UNAVAILABLE, UNKNOWN, sealed};
use crate::Text;

const URL: &str = "url";
const AUTH: &str = "auth";
const TLS: &str = "tls";
const COOKIES: &str = "cookies";
const USER_AGENT: &str = "user_agent";
const ZOOM: &str = "zoom";
const BACKGROUND_COLOR: &str = "background_color";
const SHOW_NAVIGATION: &str = "show_navigation";
const RELOAD_INTERVAL: &str = "reload_interval";
const BUTTONS: &str = "buttons";
const DEVICE_API: &str = "device_api";

/// A web page that the Remote shows: a dashboard of the integrated system, for example.
///
/// The Remote loads the page itself, from the web server of the page. The driver only
/// defines the entity, so a web view has no commands and its handler is
/// [`NoCommands`](super::NoCommands). Web views need a Remote with firmware 2.14.0 or newer;
/// an older Remote is not told of the entity.
///
/// ```
/// use ucr_integration::entity::{Webview, WebviewAuth, WebviewUserAgent};
///
/// let dashboard = Webview::entity("dashboard-energy", "Energy", "https://hub.local/energy")
///     .with_auth(WebviewAuth::bearer("eyJhbGciOiJIUzI1NiJ9.e30.abc"))
///     .with_user_agent(WebviewUserAgent::Desktop)
///     .with_zoom(70);
/// ```
///
/// The options are checked when the entity is added or redefined, because a Remote ignores
/// a web view with an invalid option without telling the driver. To change an option while
/// the driver runs, such as a token that was renewed, redefine the entity with
/// [`EntityHandle::redefine`](super::EntityHandle::redefine).
///
/// The page, its credentials and its cookies are sent to the Remote. The library keeps the
/// credentials and the cookie values out of its message trace. Do not put a token in the
/// query of the URL: the URL is no secret for the Remote.
#[derive(Debug, Clone, Copy)]
pub struct Webview;

impl Webview {
    /// Defines a web view entity that shows the page at `url`, an absolute `http` or `https`
    /// URL without a user name.
    ///
    /// `id` identifies the entity in the driver and must not change, because the Remote stores
    /// it for every entity the user configured.
    pub fn entity(
        id: impl Into<String>,
        name: impl Into<Text>,
        url: impl Into<String>,
    ) -> Entity<Webview> {
        Entity::new(uc_api::EntityType::Webview.as_ref(), id, name).option(URL, url.into())
    }
}

impl Entity<Webview> {
    /// Sets the credentials the web view sends to the server of its page, and to no other.
    #[must_use]
    pub fn with_auth(self, auth: WebviewAuth) -> Self {
        self.option(AUTH, auth.to_json())
    }

    /// Accepts the certificate with this SHA-256 fingerprint for the server of the page
    /// although it is invalid: self-signed, for example. The fingerprint is 64 hexadecimal
    /// digits, with or without `:` between the bytes.
    #[must_use]
    pub fn with_certificate(self, sha256: impl Into<String>) -> Self {
        self.option(TLS, json!({ "certificate_sha256": sha256.into() }))
    }

    /// Accepts any invalid certificate of the server of the page. This allows an attacker in
    /// the network to pose as that server: prefer [`with_certificate`](Self::with_certificate).
    #[must_use]
    pub fn allowing_invalid_certificates(self) -> Self {
        self.option(TLS, json!({ "allow_invalid_certificate": true }))
    }

    /// Adds a cookie that is set before the page is loaded. A web view has at most 20.
    #[must_use]
    pub fn with_cookie(mut self, cookie: WebviewCookie) -> Self {
        let cookies = self.def.options.entry(COOKIES).or_insert_with(|| json!([]));
        if let Value::Array(cookies) = cookies {
            cookies.push(json!(cookie));
        }
        self
    }

    /// Sets the zoom of the page in percent, from 25 to 400. The page is laid out for the
    /// zoomed size: 60 shows a page made for tablets.
    #[must_use]
    pub fn with_zoom(self, percent: u16) -> Self {
        self.option(ZOOM, percent)
    }

    /// Sets the colour behind the page and while it loads, as `#RRGGBB`. The default is
    /// white.
    #[must_use]
    pub fn with_background_color(self, color: impl Into<String>) -> Self {
        self.option(BACKGROUND_COLOR, color.into())
    }

    /// Sets how the web view names itself to the server, which decides the layout many
    /// pages send.
    #[must_use]
    pub fn with_user_agent(self, user_agent: WebviewUserAgent) -> Self {
        self.option(USER_AGENT, user_agent.as_str())
    }

    /// Shows controls to go back and forward, to reload and to close in the fullscreen web
    /// view.
    #[must_use]
    pub fn with_navigation(self) -> Self {
        self.option(SHOW_NAVIGATION, true)
    }

    /// Reloads the page every so many seconds while it is shown: 10 to 86400, or 0 for
    /// never, which is the default.
    #[must_use]
    pub fn with_reload_interval(self, seconds: u32) -> Self {
        self.option(RELOAD_INTERVAL, seconds)
    }

    /// Gives the pages of the web view the battery state of the Remote and its standby
    /// events. Every page the web view navigates to gets them: enable it only for pages that
    /// use it.
    #[must_use]
    pub fn with_device_api(self) -> Self {
        self.option(DEVICE_API, true)
    }

    /// Sets what a physical button does in the fullscreen web view. The other buttons do
    /// what the settings of the Remote say. `Home`, `Power` and `Voice` cannot be set, and
    /// a button the model of the Remote does not have is ignored.
    #[must_use]
    pub fn with_button(mut self, button: PhysicalButton, action: WebviewButtonAction) -> Self {
        let buttons = self.def.options.entry(BUTTONS).or_insert_with(|| json!({}));
        if let (Value::Object(buttons), Value::String(button)) = (buttons, json!(button)) {
            buttons.insert(button, json!(action));
        }
        self
    }

    fn option(mut self, name: &str, value: impl Into<Value>) -> Self {
        self.def.options.insert(name.to_owned(), value.into());
        self
    }
}

/// The credentials a web view sends to the server of its page.
#[derive(Clone, PartialEq, Eq)]
pub struct WebviewAuth(Credentials);

#[derive(Clone, PartialEq, Eq)]
enum Credentials {
    Basic { username: String, password: String },
    Bearer { token: String },
    Header { name: String, value: String },
}

impl WebviewAuth {
    /// A user name and a password, sent when the server asks for them (HTTP basic and
    /// digest authentication).
    pub fn basic(username: impl Into<String>, password: impl Into<String>) -> Self {
        Self(Credentials::Basic {
            username: username.into(),
            password: password.into(),
        })
    }

    /// A token, sent with every request as `Authorization: Bearer <token>`.
    pub fn bearer(token: impl Into<String>) -> Self {
        Self(Credentials::Bearer {
            token: token.into(),
        })
    }

    /// A request header with a secret value, sent with every request: `X-API-Key`, for
    /// example.
    pub fn header(name: impl Into<String>, value: impl Into<String>) -> Self {
        Self(Credentials::Header {
            name: name.into(),
            value: value.into(),
        })
    }

    fn to_json(&self) -> Value {
        match &self.0 {
            Credentials::Basic { username, password } => {
                json!({ "type": "basic", "username": username, "password": password })
            }
            Credentials::Bearer { token } => json!({ "type": "bearer", "token": token }),
            Credentials::Header { name, value } => {
                json!({ "type": "header", "header_name": name, "header_value": value })
            }
        }
    }
}

/// Without the secret.
impl fmt::Debug for WebviewAuth {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0 {
            Credentials::Basic { username, .. } => {
                write!(f, "WebviewAuth::basic({username:?}, ***)")
            }
            Credentials::Bearer { .. } => f.write_str("WebviewAuth::bearer(***)"),
            Credentials::Header { name, .. } => write!(f, "WebviewAuth::header({name:?}, ***)"),
        }
    }
}

/// A cookie a web view sets before it loads its page: a session cookie, for example.
#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct WebviewCookie {
    name: String,
    value: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    domain: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    secure: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    http_only: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    expires: Option<String>,
}

impl WebviewCookie {
    /// A cookie for the host of the page and all its paths, until the web view is closed.
    pub fn new(name: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            value: value.into(),
            domain: None,
            path: None,
            secure: None,
            http_only: None,
            expires: None,
        }
    }

    /// Sets the domain of the cookie: the host of the page or a parent domain of it.
    #[must_use]
    pub fn domain(mut self, domain: impl Into<String>) -> Self {
        self.domain = Some(domain.into());
        self
    }

    /// Sets the path of the cookie. The default is `/`.
    #[must_use]
    pub fn path(mut self, path: impl Into<String>) -> Self {
        self.path = Some(path.into());
        self
    }

    /// Sets whether the cookie is sent over HTTPS only. That is the default for a page
    /// with an `https` URL.
    #[must_use]
    pub fn secure(mut self, secure: bool) -> Self {
        self.secure = Some(secure);
        self
    }

    /// Hides the cookie from the scripts of the page.
    #[must_use]
    pub fn http_only(mut self) -> Self {
        self.http_only = Some(true);
        self
    }

    /// Sets when the cookie expires, as a date and time in RFC 3339 format such as
    /// `2027-01-01T00:00:00Z`.
    #[must_use]
    pub fn expires(mut self, date: impl Into<String>) -> Self {
        self.expires = Some(date.into());
        self
    }
}

/// Without the value.
impl fmt::Debug for WebviewCookie {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WebviewCookie")
            .field("name", &self.name)
            .field("domain", &self.domain)
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}

/// How a web view names itself to a web server.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum WebviewUserAgent {
    /// As the Remote, with its firmware version.
    Default,
    /// As a common mobile browser, to get the mobile layout of a page.
    Mobile,
    /// As a common desktop browser, to get the desktop layout of a page.
    Desktop,
    /// As this text: at most 256 visible ASCII characters and spaces.
    Custom(String),
}

impl WebviewUserAgent {
    fn as_str(&self) -> &str {
        match self {
            Self::Default => "default",
            Self::Mobile => "mobile",
            Self::Desktop => "desktop",
            Self::Custom(text) => text,
        }
    }
}

/// What a physical button does in a fullscreen web view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
#[non_exhaustive]
pub enum WebviewButtonAction {
    /// What it does below the web view: the button mapping of the activity, for example.
    Pass,
    /// A function of the web view.
    Function {
        /// The function.
        function: WebviewFunction,
    },
    /// A key event for the page, as from a keyboard.
    Key {
        /// The key.
        key: WebviewKey,
    },
}

impl From<WebviewFunction> for WebviewButtonAction {
    fn from(function: WebviewFunction) -> Self {
        Self::Function { function }
    }
}

impl From<WebviewKey> for WebviewButtonAction {
    fn from(key: WebviewKey) -> Self {
        Self::Key { key }
    }
}

/// A function of a web view that a button can have.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
#[allow(missing_docs)] // The names say it.
pub enum WebviewFunction {
    ZoomIn,
    ZoomOut,
    ZoomReset,
    ScrollUp,
    ScrollDown,
    PageUp,
    PageDown,
    Top,
    Bottom,
    Back,
    Forward,
    /// Go back, or close the web view on its first page.
    BackOrClose,
    Reload,
    Stop,
    Close,
    ToggleNavigation,
    FocusNext,
    FocusPrevious,
    /// The button does nothing.
    None,
}

/// A key a button can send to the page of a web view: the `key` of the keyboard event the
/// page receives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
#[allow(missing_docs)] // The names are those of the UI Events key values.
pub enum WebviewKey {
    ArrowUp,
    ArrowDown,
    ArrowLeft,
    ArrowRight,
    Enter,
    Escape,
    Backspace,
    Tab,
    PageUp,
    PageDown,
    Home,
    End,
    ContextMenu,
    BrowserBack,
    BrowserForward,
    BrowserRefresh,
    BrowserStop,
    Exit,
    AudioVolumeUp,
    AudioVolumeDown,
    AudioVolumeMute,
    ChannelUp,
    ChannelDown,
    MediaPlayPause,
    MediaPlay,
    MediaPause,
    MediaStop,
    MediaRecord,
    MediaRewind,
    MediaFastForward,
    MediaTrackPrevious,
    MediaTrackNext,
    ColorF0Red,
    ColorF1Green,
    ColorF2Yellow,
    ColorF3Blue,
}

/// The state of a web view entity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum WebviewState {
    /// The web view can be shown.
    On,
    /// The web server of the page cannot be reached. The Remote shows the entity as
    /// inactive.
    Unavailable,
    /// It is not known whether the page can be shown.
    Unknown,
}

/// A change of attributes of a web view entity. Only what is set is reported.
///
/// A driver does not have to report a state: the Remote then takes the web view as on.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WebviewUpdate {
    state: Option<WebviewState>,
}

impl WebviewUpdate {
    /// An update that changes nothing yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the state.
    #[must_use]
    pub fn state(mut self, state: WebviewState) -> Self {
        self.state = Some(state);
        self
    }
}

impl From<WebviewState> for WebviewUpdate {
    fn from(state: WebviewState) -> Self {
        Self::new().state(state)
    }
}

impl sealed::Sealed for Webview {}

impl EntityKind for Webview {
    /// The Remote executes the commands of a web view itself.
    type Command = std::convert::Infallible;
    type Update = WebviewUpdate;

    fn parse_command(
        cmd_id: &str,
        _params: Map<String, Value>,
    ) -> Result<Self::Command, CommandError> {
        Err(CommandError::unknown_command(cmd_id))
    }

    fn attributes(update: Self::Update) -> Map<String, Value> {
        let mut attributes = Map::new();
        if let Some(state) = update.state {
            let state = match state {
                WebviewState::On => "ON",
                WebviewState::Unavailable => UNAVAILABLE,
                WebviewState::Unknown => UNKNOWN,
            };
            attributes.insert(STATE.to_owned(), state.into());
        }
        attributes
    }

    fn validate(_features: &[String], options: &Map<String, Value>) -> Result<(), String> {
        check::options(options)
    }
}

/// The rules of the Integration API for the options of a web view that need no knowledge
/// of the Remote. An error starts with the path of the option.
mod check {
    use serde_json::{Map, Value};

    use super::{
        AUTH, BACKGROUND_COLOR, BUTTONS, COOKIES, PhysicalButton, RELOAD_INTERVAL, TLS, URL,
        USER_AGENT, WebviewButtonAction, ZOOM,
    };

    const MAX_URL: usize = 2048;
    const MAX_NAME: usize = 256;
    const MAX_SECRET: usize = 4096;
    const MAX_COOKIES: usize = 20;
    /// Request headers a web view cannot set, in lower case.
    const FIXED_HEADERS: [&str; 15] = [
        "host",
        "cookie",
        "cookie2",
        "content-length",
        "content-type",
        "connection",
        "keep-alive",
        "transfer-encoding",
        "upgrade",
        "te",
        "trailer",
        "expect",
        "origin",
        "referer",
        "user-agent",
    ];

    type Check = Result<(), String>;

    fn fail(option: &str, problem: &str) -> Check {
        Err(format!("options.{option}: {problem}"))
    }

    /// The text of a member, if it is there. `Err` if it is no text.
    fn text<'a>(map: &'a Map<String, Value>, name: &str) -> Result<Option<&'a str>, ()> {
        match map.get(name) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(text)) => Ok(Some(text)),
            Some(_) => Err(()),
        }
    }

    pub(super) fn options(options: &Map<String, Value>) -> Check {
        match text(options, URL) {
            Ok(Some(address)) => url(address)?,
            _ => return fail(URL, "the page of the web view is missing"),
        }
        match options.get(AUTH) {
            None => {}
            Some(Value::Object(credentials)) => auth(credentials)?,
            Some(_) => return fail(AUTH, "not an object"),
        }
        if let Some(tls) = options.get(TLS) {
            let fingerprint = tls.get("certificate_sha256").filter(|f| !f.is_null());
            if fingerprint.is_some_and(|f| !f.as_str().is_some_and(is_fingerprint)) {
                return fail(
                    "tls.certificate_sha256",
                    "not a SHA-256 fingerprint of 64 hexadecimal digits",
                );
            }
        }
        match options.get(COOKIES) {
            None => {}
            Some(Value::Array(cookies)) if cookies.len() <= MAX_COOKIES => {
                for (index, item) in cookies.iter().enumerate() {
                    cookie(index, item)?;
                }
            }
            Some(_) => return fail(COOKIES, "more than 20 cookies"),
        }
        if let Some(zoom) = options.get(ZOOM)
            && !zoom.as_u64().is_some_and(|zoom| (25..=400).contains(&zoom))
        {
            return fail(ZOOM, "not from 25 to 400");
        }
        if let Some(color) = options.get(BACKGROUND_COLOR)
            && !color.as_str().is_some_and(is_color)
        {
            return fail(BACKGROUND_COLOR, "not a colour of the form #RRGGBB");
        }
        if let Some(interval) = options.get(RELOAD_INTERVAL) {
            let valid = |seconds: u64| seconds == 0 || (10..=86_400).contains(&seconds);
            if !interval.as_u64().is_some_and(valid) {
                return fail(RELOAD_INTERVAL, "neither 0 nor from 10 to 86400");
            }
        }
        if let Some(agent) = options.get(USER_AGENT) {
            let valid = |agent: &str| {
                let visible = agent.chars().all(|c| c == ' ' || c.is_ascii_graphic());
                !agent.is_empty() && agent.len() <= MAX_NAME && visible
            };
            if !agent.as_str().is_some_and(valid) {
                return fail(
                    USER_AGENT,
                    "not 1 to 256 visible ASCII characters and spaces",
                );
            }
        }
        match options.get(BUTTONS) {
            None => Ok(()),
            Some(Value::Object(buttons)) => buttons.iter().try_for_each(button),
            Some(_) => fail(BUTTONS, "not an object"),
        }
    }

    fn url(address: &str) -> Check {
        let lower = address.to_ascii_lowercase();
        let rest = ["http://", "https://"]
            .iter()
            .find_map(|scheme| lower.strip_prefix(scheme));
        let Some(rest) = rest else {
            return fail(URL, "not an absolute http or https URL");
        };
        if address.chars().count() > MAX_URL {
            return fail(URL, "longer than 2048 characters");
        }
        if address.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return fail(URL, "contains a space or a control character");
        }
        let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
        if authority.contains('@') {
            return fail(
                URL,
                "contains a user name; set the credentials with `with_auth`",
            );
        }
        let host = authority
            .rsplit_once(':')
            .map_or(authority, |(host, port)| {
                // An IPv6 address has colons of its own.
                if port.contains(']') { authority } else { host }
            });
        if host.is_empty() {
            return fail(URL, "has no host");
        }
        Ok(())
    }

    /// A value of a header: visible ASCII, spaces and tabs, none of the two at an end.
    fn is_header_value(value: &str) -> bool {
        let inside = |c: char| c == ' ' || c == '\t' || c.is_ascii_graphic();
        let edge = |c: Option<char>| c.is_none_or(|c| c.is_ascii_graphic());
        value.chars().all(inside) && edge(value.chars().next()) && edge(value.chars().last())
    }

    /// A token of HTTP: the characters of a header or cookie name.
    fn is_token(name: &str) -> bool {
        let token = |c: char| c.is_ascii_alphanumeric() || "!#$%&'*+-.^_`|~".contains(c);
        !name.is_empty() && name.chars().all(token)
    }

    fn auth(credentials: &Map<String, Value>) -> Check {
        let text = |name: &str| text(credentials, name).unwrap_or(None);
        let secret = |name: &str, max: usize, header: bool| match text(name) {
            Some(value) if value.chars().count() > max => fail(&format!("auth.{name}"), "too long"),
            Some(value) if header && !is_header_value(value) => fail(
                &format!("auth.{name}"),
                "not visible ASCII characters, or a space at an end",
            ),
            _ => Ok(()),
        };
        match text("type") {
            Some("none") | None => Ok(()),
            Some("basic") => {
                let username = text("username").unwrap_or_default();
                if username.is_empty() || username.chars().count() > MAX_NAME {
                    return fail("auth.username", "not 1 to 256 characters");
                }
                secret("password", MAX_NAME, false)
            }
            Some("bearer") => secret("token", MAX_SECRET, true),
            Some("header") => {
                let name = text("header_name").unwrap_or_default();
                let lower = name.to_ascii_lowercase();
                if !is_token(name) || name.len() > 64 {
                    return fail(
                        "auth.header_name",
                        "not a header name of 1 to 64 characters",
                    );
                }
                let fixed = FIXED_HEADERS.contains(&lower.as_str());
                if fixed || lower.starts_with("proxy-") || lower.starts_with("sec-") {
                    return fail("auth.header_name", "a header that a web view cannot set");
                }
                secret("header_value", MAX_SECRET, true)
            }
            Some(_) => fail("auth.type", "not none, basic, bearer or header"),
        }
    }

    fn is_fingerprint(fingerprint: &str) -> bool {
        // Bytes of two digits, all separated by a colon or none.
        let digits: Vec<&str> = if fingerprint.contains(':') {
            fingerprint.split(':').collect()
        } else {
            fingerprint
                .as_bytes()
                .chunks(2)
                .map(|byte| std::str::from_utf8(byte).unwrap_or_default())
                .collect()
        };
        let byte = |byte: &&str| byte.len() == 2 && byte.chars().all(|c| c.is_ascii_hexdigit());
        digits.len() == 32 && digits.iter().all(byte)
    }

    fn is_color(color: &str) -> bool {
        let digits = color.strip_prefix('#').unwrap_or_default();
        digits.len() == 6 && digits.chars().all(|c| c.is_ascii_hexdigit())
    }

    fn cookie(index: usize, cookie: &Value) -> Check {
        let fail =
            |member: &str, problem: &str| fail(&format!("cookies[{index}].{member}"), problem);
        let Some(cookie) = cookie.as_object() else {
            return fail("name", "the cookie is not an object");
        };
        let text = |name: &str| text(cookie, name).unwrap_or(None);
        let name = text("name").unwrap_or_default();
        if !is_token(name) || name.len() > MAX_NAME {
            return fail("name", "not a cookie name of 1 to 256 characters");
        }
        let value = text("value").unwrap_or_default();
        let bare = value
            .strip_prefix('"')
            .and_then(|value| value.strip_suffix('"'))
            .unwrap_or(value);
        let octet = |c: char| c.is_ascii_graphic() && !"\",;\\".contains(c);
        if value.is_empty() || value.len() > MAX_SECRET || !bare.chars().all(octet) {
            return fail("value", "missing, too long or not a cookie value");
        }
        if text("domain").is_some_and(|domain| domain.is_empty() || domain.len() > 255) {
            return fail("domain", "not 1 to 255 characters");
        }
        if let Some(path) = text("path") {
            let valid = |c: char| c.is_ascii() && !c.is_ascii_control() && c != ';';
            if !path.starts_with('/') || path.len() > 1024 || !path.chars().all(valid) {
                return fail(
                    "path",
                    "not a path of at most 1024 characters that starts with /",
                );
            }
        }
        Ok(())
    }

    fn button((name, action): (&String, &Value)) -> Check {
        let option = format!("buttons.{name}");
        let button = serde_json::from_value::<PhysicalButton>(name.as_str().into());
        match button {
            Ok(PhysicalButton::Home | PhysicalButton::Power | PhysicalButton::Voice) => {
                return fail(&option, "a button with a fixed function");
            }
            Ok(_) => {}
            Err(_) => return fail(&option, "not a button of a Remote"),
        }
        match serde_json::from_value::<WebviewButtonAction>(action.clone()) {
            Ok(_) => Ok(()),
            Err(_) => fail(&option, "not an action of a button"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dashboard() -> Entity<Webview> {
        Webview::entity("dashboard", "Dashboard", "https://hub.local/energy?kiosk=1")
    }

    /// The first problem of the definition.
    fn problem(entity: Entity<Webview>) -> String {
        Webview::validate(&entity.def.features, &entity.def.options).unwrap_err()
    }

    fn valid(entity: Entity<Webview>) {
        let checked = Webview::validate(&entity.def.features, &entity.def.options);
        assert_eq!(checked, Ok(()));
    }

    #[test]
    fn a_definition_has_the_documented_form() {
        let entity = dashboard()
            .with_auth(WebviewAuth::bearer("eyJ.rotated.token"))
            .with_certificate("AB:".repeat(31) + "ab")
            .with_cookie(WebviewCookie::new("layout", "compact"))
            .with_cookie(
                WebviewCookie::new("session", "\"abc\"")
                    .domain("hub.local")
                    .path("/energy")
                    .secure(false)
                    .http_only()
                    .expires("2027-01-01T00:00:00Z"),
            )
            .with_user_agent(WebviewUserAgent::Desktop)
            .with_zoom(70)
            .with_background_color("#102030")
            .with_navigation()
            .with_reload_interval(60)
            .with_device_api()
            .with_button(PhysicalButton::Back, WebviewFunction::BackOrClose.into())
            .with_button(PhysicalButton::VolumeUp, WebviewButtonAction::Pass)
            .with_button(PhysicalButton::ChannelUp, WebviewKey::ChannelUp.into());
        assert_eq!(entity.def.entity_type, "webview");
        assert!(entity.def.features.is_empty());
        assert_eq!(
            Value::Object(entity.def.options.clone()),
            json!({
                "url": "https://hub.local/energy?kiosk=1",
                "auth": { "type": "bearer", "token": "eyJ.rotated.token" },
                "tls": { "certificate_sha256": "AB:".repeat(31) + "ab" },
                "cookies": [
                    { "name": "layout", "value": "compact" },
                    {
                        "name": "session", "value": "\"abc\"", "domain": "hub.local",
                        "path": "/energy", "secure": false, "http_only": true,
                        "expires": "2027-01-01T00:00:00Z"
                    }
                ],
                "user_agent": "desktop",
                "zoom": 70,
                "background_color": "#102030",
                "show_navigation": true,
                "reload_interval": 60,
                "device_api": true,
                "buttons": {
                    "BACK": { "action": "function", "function": "back_or_close" },
                    "VOLUME_UP": { "action": "pass" },
                    "CHANNEL_UP": { "action": "key", "key": "ChannelUp" }
                }
            })
        );
        valid(entity);

        let basic = dashboard().with_auth(WebviewAuth::basic("admin", "s3cret"));
        assert_eq!(
            basic.def.options["auth"],
            json!({ "type": "basic", "username": "admin", "password": "s3cret" })
        );
        valid(basic);
        let header = dashboard()
            .with_auth(WebviewAuth::header("X-API-Key", "k3y"))
            .allowing_invalid_certificates()
            .with_user_agent(WebviewUserAgent::Custom("Remote Dashboard/1.0".into()));
        assert_eq!(
            header.def.options["auth"],
            json!({ "type": "header", "header_name": "X-API-Key", "header_value": "k3y" })
        );
        assert_eq!(
            header.def.options["tls"],
            json!({ "allow_invalid_certificate": true })
        );
        assert_eq!(header.def.options["user_agent"], "Remote Dashboard/1.0");
        valid(header);
    }

    #[test]
    fn the_state_is_the_only_attribute() {
        let attributes = |update: WebviewUpdate| Value::Object(Webview::attributes(update));
        assert_eq!(
            attributes(WebviewState::On.into()),
            json!({ "state": "ON" })
        );
        assert_eq!(
            attributes(WebviewState::Unavailable.into()),
            json!({ "state": "UNAVAILABLE" })
        );
        assert_eq!(
            attributes(WebviewState::Unknown.into()),
            json!({ "state": "UNKNOWN" })
        );
        assert_eq!(attributes(WebviewUpdate::new()), json!({}));
        assert!(Webview::parse_command("open", Map::new()).is_err());
    }

    #[test]
    fn the_page_is_checked() {
        let page = |url: &str| Webview::entity("w", "W", url);
        for url in [
            "http://10.0.0.2",
            "HTTPS://hub.local:8443/a?b=c#d",
            "http://[fe80::1]:8080/",
            "https://hub.local/user@home",
        ] {
            valid(page(url));
        }
        for (url, problem_of) in [
            ("hub.local/energy", "not an absolute http or https URL"),
            ("file:///etc/passwd", "not an absolute http or https URL"),
            ("javascript:alert(1)", "not an absolute http or https URL"),
            ("https://user:secret@hub.local/", "contains a user name"),
            ("https://", "has no host"),
            ("https://:8443/", "has no host"),
            ("https://hub.local/a b", "contains a space"),
        ] {
            let found = problem(page(url));
            assert!(found.starts_with("options.url: "), "{found}");
            assert!(found.contains(problem_of), "{url}: {found}");
        }
        let long = format!("https://hub.local/{}", "a".repeat(2048));
        assert!(problem(page(&long)).contains("longer than 2048"));
        let mut missing = page("https://hub.local");
        missing.def.options.remove("url");
        assert!(problem(missing).contains("missing"));
    }

    #[test]
    fn the_credentials_are_checked() {
        for (auth, option) in [
            (WebviewAuth::basic("", "secret"), "auth.username"),
            (
                WebviewAuth::basic("u".repeat(257), "secret"),
                "auth.username",
            ),
            (
                WebviewAuth::basic("admin", "p".repeat(257)),
                "auth.password",
            ),
            (WebviewAuth::bearer("t".repeat(4097)), "auth.token"),
            (WebviewAuth::bearer(" token"), "auth.token"),
            (WebviewAuth::bearer("tök"), "auth.token"),
            (WebviewAuth::header("", "v"), "auth.header_name"),
            (WebviewAuth::header("X Key", "v"), "auth.header_name"),
            (WebviewAuth::header("x".repeat(65), "v"), "auth.header_name"),
            (WebviewAuth::header("Cookie", "v"), "auth.header_name"),
            (WebviewAuth::header("user-agent", "v"), "auth.header_name"),
            (
                WebviewAuth::header("Sec-Fetch-Site", "v"),
                "auth.header_name",
            ),
            (
                WebviewAuth::header("Proxy-Authorization", "v"),
                "auth.header_name",
            ),
            (WebviewAuth::header("X-API-Key", "v\n"), "auth.header_value"),
        ] {
            let found = problem(dashboard().with_auth(auth.clone()));
            assert!(
                found.starts_with(&format!("options.{option}: ")),
                "{auth:?}: {found}"
            );
        }
        valid(dashboard().with_auth(WebviewAuth::bearer("a token with\tspaces")));
        valid(dashboard().with_auth(WebviewAuth::basic("admin", "pässword")));
    }

    #[test]
    fn the_other_options_are_checked() {
        let named = |entity: Entity<Webview>, option: &str| {
            let found = problem(entity);
            assert!(found.starts_with(&format!("options.{option}: ")), "{found}");
        };
        named(
            dashboard().with_certificate("ab:cd"),
            "tls.certificate_sha256",
        );
        named(
            dashboard().with_certificate("g".repeat(64)),
            "tls.certificate_sha256",
        );
        named(
            dashboard().with_certificate("abc:".repeat(16)),
            "tls.certificate_sha256",
        );
        valid(dashboard().with_certificate("0f".repeat(32)));

        for zoom in [0, 24, 401] {
            named(dashboard().with_zoom(zoom), "zoom");
        }
        valid(dashboard().with_zoom(25).with_reload_interval(0));
        valid(dashboard().with_zoom(400).with_reload_interval(86_400));
        for interval in [1, 9, 86_401] {
            named(
                dashboard().with_reload_interval(interval),
                "reload_interval",
            );
        }
        for color in ["white", "#FFF", "#GGGGGG", "102030"] {
            named(dashboard().with_background_color(color), "background_color");
        }
        for agent in ["", "Rémote", &"a".repeat(257)] {
            let agent = WebviewUserAgent::Custom(agent.to_owned());
            named(dashboard().with_user_agent(agent), "user_agent");
        }

        let cookie = |cookie: WebviewCookie, member: &str| {
            let entity = dashboard()
                .with_cookie(WebviewCookie::new("first", "1"))
                .with_cookie(cookie);
            named(entity, &format!("cookies[1].{member}"));
        };
        cookie(WebviewCookie::new("", "v"), "name");
        cookie(WebviewCookie::new("a b", "v"), "name");
        cookie(WebviewCookie::new("n", ""), "value");
        cookie(WebviewCookie::new("n", "a;b"), "value");
        cookie(WebviewCookie::new("n", "v".repeat(4097)), "value");
        cookie(WebviewCookie::new("n", "v").domain(""), "domain");
        cookie(WebviewCookie::new("n", "v").path("energy"), "path");
        cookie(WebviewCookie::new("n", "v").path("/a;b"), "path");
        let many = (0..21).fold(dashboard(), |entity, n| {
            entity.with_cookie(WebviewCookie::new(format!("c{n}"), "v"))
        });
        named(many, "cookies");

        for button in [
            PhysicalButton::Home,
            PhysicalButton::Power,
            PhysicalButton::Voice,
        ] {
            let entity = dashboard().with_button(button, WebviewButtonAction::Pass);
            assert!(problem(entity).contains("a button with a fixed function"));
        }
        // What only JSON can say.
        let mut entity = dashboard();
        entity
            .def
            .options
            .insert("buttons".into(), json!({ "ENTER": { "action": "pass" } }));
        named(entity, "buttons.ENTER");
        let mut entity = dashboard();
        let action = json!({ "BACK": { "action": "function", "function": "explode" } });
        entity.def.options.insert("buttons".into(), action);
        named(entity, "buttons.BACK");
    }

    #[test]
    fn secrets_are_not_in_the_debug_output() {
        let shown = format!(
            "{:?} {:?} {:?} {:?}",
            WebviewAuth::basic("admin", "s3cret-password"),
            WebviewAuth::bearer("s3cret-token"),
            WebviewAuth::header("X-API-Key", "s3cret-key"),
            WebviewCookie::new("session", "s3cret-cookie"),
        );
        assert!(!shown.contains("s3cret"), "{shown}");
        assert!(
            shown.contains("admin") && shown.contains("X-API-Key") && shown.contains("session")
        );
    }
}
