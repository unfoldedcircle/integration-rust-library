//! The pages a setup flow shows to the user.

use tracing::warn;
use uc_api::model::settings as wire;

use crate::Text;

/// The longest image of a confirmation page, in base64 characters.
const MAX_IMAGE: usize = 32_768;

/// A page with fields for the user to fill in.
///
/// ```
/// use ucr_integration::setup::{Field, Form};
///
/// let form = Form::new("Connect to the hub")
///     .field(Field::label("info", "Note", "The hub must be in pairing mode."))
///     .field(Field::text("address", "IP address").pattern(r"^[0-9.]+$"))
///     .field(Field::number("port", "Port", 8080).min(1).max(65535))
///     .field(Field::password("pin", "PIN"))
///     .field(Field::checkbox("tls", "Use TLS", true))
///     .field(Field::dropdown("room", "Room", [("living", "Living room"), ("kitchen", "Kitchen")]));
/// ```
///
/// The user's values come back as [`InputValues`](super::InputValues), by the id of the field.
#[derive(Debug, Clone)]
pub struct Form {
    id: Option<String>,
    title: Text,
    fields: Vec<wire::Setting>,
}

impl Form {
    /// A page with a title and no fields yet.
    pub fn new(title: impl Into<Text>) -> Self {
        Self {
            id: None,
            title: title.into(),
            fields: Vec::new(),
        }
    }

    /// Names the page in the log of the driver. The id is not sent to the Remote.
    ///
    /// ```
    /// use ucr_integration::setup::{Field, Form};
    ///
    /// let form = Form::new("Pairing").id("pin").field(Field::text("pin", "PIN"));
    /// ```
    #[must_use]
    pub fn id(mut self, id: impl Into<String>) -> Self {
        self.id = Some(id.into());
        self
    }

    /// The id of the page, if it has one.
    pub(crate) fn page_id(&self) -> Option<&str> {
        self.id.as_deref()
    }

    /// The title of the page.
    #[cfg(any(test, feature = "testing"))]
    pub(crate) fn title(&self) -> &Text {
        &self.title
    }

    /// The form with the fields of `other` after its own, except those with the id of one of
    /// its own.
    pub(crate) fn with_fields_of(mut self, other: Form) -> Self {
        let own: Vec<String> = self.fields.iter().map(|field| field.id.clone()).collect();
        let others = other.fields.into_iter();
        self.fields
            .extend(others.filter(|field| !own.contains(&field.id)));
        self
    }

    /// The form with only the fields whose id `keep` accepts.
    pub(crate) fn retain_fields(mut self, mut keep: impl FnMut(&str) -> bool) -> Self {
        self.fields.retain(|field| keep(&field.id));
        self
    }

    /// The ids of the fields, in their order.
    #[cfg(any(test, feature = "testing"))]
    pub(crate) fn field_ids(&self) -> Vec<String> {
        self.fields.iter().map(|field| field.id.clone()).collect()
    }

    /// Adds a field below the ones added before.
    #[must_use]
    pub fn field(mut self, field: impl Into<Field>) -> Self {
        self.fields.push(field.into().0);
        self
    }

    /// The page with a text at its top, for a Remote that cannot show an error with a page.
    pub(crate) fn with_message(mut self, message: Text) -> Self {
        let field = Field::label("ucr_setup_message", "⚠", message);
        self.fields.insert(0, field.0);
        self
    }

    pub(crate) fn to_wire(&self) -> wire::SettingsPage {
        wire::SettingsPage {
            title: self.title.to_map(),
            settings: self.fields.clone(),
        }
    }
}

/// A field of a [`Form`]. Created by the functions of this type, one per kind of field.
///
/// Every field has an id, by which the flow reads the user's value, and a label shown next to
/// it.
#[derive(Debug, Clone)]
pub struct Field(pub(crate) wire::Setting);

impl Field {
    fn new(id: impl Into<String>, label: impl Into<Text>, field: wire::Field) -> Self {
        Self(wire::Setting {
            id: id.into(),
            label: label.into().to_map(),
            field,
        })
    }

    /// A single line of text.
    pub fn text(id: impl Into<String>, label: impl Into<Text>) -> TextField {
        TextField::new(id, label, TextKind::Text)
    }

    /// A single line of text that is not shown while it is typed.
    pub fn password(id: impl Into<String>, label: impl Into<Text>) -> TextField {
        TextField::new(id, label, TextKind::Password)
    }

    /// Several lines of text.
    pub fn textarea(id: impl Into<String>, label: impl Into<Text>) -> TextField {
        TextField::new(id, label, TextKind::Textarea)
    }

    /// A number, with the value it has at first.
    pub fn number(
        id: impl Into<String>,
        label: impl Into<Text>,
        value: impl Into<f64>,
    ) -> NumberField {
        NumberField {
            id: id.into(),
            label: label.into(),
            value: value.into(),
            min: None,
            max: None,
            steps: None,
            decimals: None,
            unit: None,
        }
    }

    /// A checkbox, checked or not at first. Its value is `true` or `false`, see
    /// [`InputValues::checked`](super::InputValues::checked).
    pub fn checkbox(id: impl Into<String>, label: impl Into<Text>, checked: bool) -> Field {
        let checkbox = wire::Checkbox { value: checked };
        Self::new(id, label, wire::Field::Checkbox(checkbox))
    }

    /// A choice of one item. Each item has an id, which is the value of the field, and a label.
    pub fn dropdown<I, L>(
        id: impl Into<String>,
        label: impl Into<Text>,
        items: impl IntoIterator<Item = (I, L)>,
    ) -> DropdownField
    where
        I: Into<String>,
        L: Into<Text>,
    {
        let item = |(id, label): (I, L)| wire::DropdownItem {
            id: id.into(),
            label: label.into().to_map(),
        };
        DropdownField {
            id: id.into(),
            label: label.into(),
            items: items.into_iter().map(item).collect(),
            selected: None,
        }
    }

    /// A text for the user to read. It has no value.
    pub fn label(id: impl Into<String>, label: impl Into<Text>, text: impl Into<Text>) -> Field {
        let text = wire::Label {
            value: text.into().to_map(),
        };
        Self::new(id, label, wire::Field::Label(text))
    }
}

#[derive(Debug, Clone, Copy)]
enum TextKind {
    Text,
    Password,
    Textarea,
}

/// A text, password or textarea field. Created by [`Field::text`], [`Field::password`] and
/// [`Field::textarea`].
#[derive(Debug, Clone)]
pub struct TextField {
    id: String,
    label: Text,
    kind: TextKind,
    value: Option<String>,
    pattern: Option<String>,
}

impl TextField {
    fn new(id: impl Into<String>, label: impl Into<Text>, kind: TextKind) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            kind,
            value: None,
            pattern: None,
        }
    }

    /// Sets the text the field has at first.
    #[must_use]
    pub fn value(mut self, value: impl Into<String>) -> Self {
        self.value = Some(value.into());
        self
    }

    /// Sets a regular expression the text has to match before the user can submit the page.
    /// A textarea has no pattern; it is ignored there.
    #[must_use]
    pub fn pattern(mut self, regex: impl Into<String>) -> Self {
        self.pattern = Some(regex.into());
        self
    }
}

impl From<TextField> for Field {
    fn from(field: TextField) -> Self {
        let (value, regex) = (field.value, field.pattern);
        let wire = match field.kind {
            TextKind::Text => wire::Field::Text(wire::Text { value, regex }),
            TextKind::Password => wire::Field::Password(wire::Password { value, regex }),
            TextKind::Textarea => wire::Field::Textarea(wire::Textarea { value }),
        };
        Field::new(field.id, field.label, wire)
    }
}

/// A number field. Created by [`Field::number`].
#[derive(Debug, Clone)]
pub struct NumberField {
    id: String,
    label: Text,
    value: f64,
    min: Option<f64>,
    max: Option<f64>,
    steps: Option<f64>,
    decimals: Option<u8>,
    unit: Option<Text>,
}

impl NumberField {
    /// Sets the smallest value the user can enter.
    #[must_use]
    pub fn min(mut self, min: impl Into<f64>) -> Self {
        self.min = Some(min.into());
        self
    }

    /// Sets the largest value the user can enter.
    #[must_use]
    pub fn max(mut self, max: impl Into<f64>) -> Self {
        self.max = Some(max.into());
        self
    }

    /// Sets by how much the value changes with one step of the input control, for example
    /// `0.5` for a number with decimal places.
    #[must_use]
    pub fn steps(mut self, steps: impl Into<f64>) -> Self {
        self.steps = Some(steps.into());
        self
    }

    /// Sets how many decimal places the user can enter. Without it the number is whole.
    #[must_use]
    pub fn decimals(mut self, decimals: u8) -> Self {
        self.decimals = Some(decimals);
        self
    }

    /// Sets the unit shown next to the number, for example `ms`.
    #[must_use]
    pub fn unit(mut self, unit: impl Into<Text>) -> Self {
        self.unit = Some(unit.into());
        self
    }
}

impl From<NumberField> for Field {
    fn from(field: NumberField) -> Self {
        // A number without decimal places is sent as an integer. A number the page cannot
        // carry is left out or limited, with a warning: the setup goes on for the user.
        let whole = field.decimals.unwrap_or(0) == 0;
        let id = field.id.as_str();
        let number = |name: &str, value: f64| {
            let float = value as f32;
            if !value.is_finite() || !float.is_finite() {
                warn!(field = id, name, %value, "a setup field number that cannot be sent is left out");
                return None;
            }
            if !whole {
                return Some(wire::IntOrFloat::Float(float));
            }
            let rounded = value.round();
            if rounded < f64::from(i32::MIN) || rounded > f64::from(i32::MAX) {
                warn!(field = id, name, %value, "a setup field number is limited to a whole number");
            }
            // Saturates at the limits of `i32`.
            Some(wire::IntOrFloat::Int(rounded as i32))
        };
        let min = field.min.and_then(|min| number("min", min));
        let max = field.max.and_then(|max| number("max", max));
        // A value that cannot be sent is 0, or the nearest limit if 0 is out of the range.
        let as_f64 = |n: &wire::IntOrFloat| match *n {
            wire::IntOrFloat::Int(n) => f64::from(n),
            wire::IntOrFloat::Float(n) => f64::from(n),
        };
        let zero = if whole {
            wire::IntOrFloat::Int(0)
        } else {
            wire::IntOrFloat::Float(0.0)
        };
        let fallback = match (&min, &max) {
            (Some(min), _) if as_f64(min) > 0.0 => min.clone(),
            (_, Some(max)) if as_f64(max) < 0.0 => max.clone(),
            _ => zero,
        };
        let wire = wire::Number {
            value: number("value", field.value).unwrap_or(fallback),
            min,
            max,
            steps: field.steps.and_then(|steps| number("steps", steps)),
            decimals: field.decimals,
            unit: field.unit.map(|unit| unit.to_map()),
        };
        Field::new(field.id, field.label, wire::Field::Number(wire))
    }
}

/// A dropdown field. Created by [`Field::dropdown`].
#[derive(Debug, Clone)]
pub struct DropdownField {
    id: String,
    label: Text,
    items: Vec<wire::DropdownItem>,
    selected: Option<String>,
}

impl DropdownField {
    /// Sets the item that is selected at first, by its id. Without it the first item is: the
    /// library sends its id, since a UI may otherwise show no item selected.
    #[must_use]
    pub fn selected(mut self, id: impl Into<String>) -> Self {
        self.selected = Some(id.into());
        self
    }
}

impl From<DropdownField> for Field {
    fn from(field: DropdownField) -> Self {
        let first = || field.items.first().map(|item| item.id.clone());
        let wire = wire::Dropdown {
            value: field.selected.or_else(first),
            items: field.items,
        };
        Field::new(field.id, field.label, wire::Field::Dropdown(wire))
    }
}

/// A page that asks the user to do something and confirm it, for example to press a button on
/// a device.
///
/// ```
/// use ucr_integration::setup::Confirmation;
///
/// let confirmation = Confirmation::new("Pairing")
///     .message("Press the button on the hub, then continue.")
///     .footer("The button is on the back.");
/// ```
#[derive(Debug, Clone)]
pub struct Confirmation {
    id: Option<String>,
    title: Text,
    message: Option<Text>,
    image: Option<String>,
    footer: Option<Text>,
    error: Option<Text>,
}

impl Confirmation {
    /// A confirmation page with a title.
    pub fn new(title: impl Into<Text>) -> Self {
        Self {
            id: None,
            title: title.into(),
            message: None,
            image: None,
            footer: None,
            error: None,
        }
    }

    /// Names the page in the log of the driver. The id is not sent to the Remote.
    ///
    /// ```
    /// use ucr_integration::setup::Confirmation;
    ///
    /// let confirmation = Confirmation::new("Pairing").id("link_button");
    /// ```
    #[must_use]
    pub fn id(mut self, id: impl Into<String>) -> Self {
        self.id = Some(id.into());
        self
    }

    /// Sets an error that says what went wrong, to show the page again after it, for example
    /// when the user confirmed but the button on the device was not pressed.
    ///
    /// The Remote shows the error with the page. A Remote with an Integration API older than
    /// 0.19 cannot: it gets the error at the top of the message instead.
    ///
    /// ```
    /// use ucr_integration::setup::{Confirmation, SetupContext, SetupError};
    ///
    /// # async fn pressed() -> bool { true }
    /// async fn link(ctx: &mut SetupContext) -> Result<(), SetupError> {
    ///     let page = Confirmation::new("Link the hub").message("Press the button on the hub.");
    ///     ctx.confirm(page.clone()).await?;
    ///     while !pressed().await {
    ///         ctx.confirm(page.clone().error("Button not pressed")).await?;
    ///     }
    ///     Ok(())
    /// }
    /// ```
    #[must_use]
    pub fn error(mut self, message: impl Into<Text>) -> Self {
        self.error = Some(message.into());
        self
    }

    /// Sets the text below the title. Markdown is supported.
    #[must_use]
    pub fn message(mut self, message: impl Into<Text>) -> Self {
        self.message = Some(message.into());
        self
    }

    /// Sets an image shown below the message: a PNG or JPEG, base64 encoded, at most 32768
    /// characters. A larger image is left out, with a warning.
    #[must_use]
    pub fn image(mut self, base64: impl Into<String>) -> Self {
        self.image = Some(base64.into());
        self
    }

    /// Sets the text below the message and the image. Markdown is supported.
    #[must_use]
    pub fn footer(mut self, footer: impl Into<Text>) -> Self {
        self.footer = Some(footer.into());
        self
    }

    /// The id of the page, if it has one.
    pub(crate) fn page_id(&self) -> Option<&str> {
        self.id.as_deref()
    }

    /// The title of the page.
    #[cfg(any(test, feature = "testing"))]
    pub(crate) fn title(&self) -> &Text {
        &self.title
    }

    /// Takes the error of the page, which is sent apart from the page.
    pub(crate) fn take_error(&mut self) -> Option<Text> {
        self.error.take()
    }

    /// The page with a text at the top of its message, for a Remote that cannot show an error
    /// with a page.
    pub(crate) fn with_message(mut self, message: Text) -> Self {
        self.message = Some(match self.message {
            Some(below) => message.above(&below),
            None => message,
        });
        self
    }

    pub(crate) fn to_wire(&self) -> wire::ConfirmationPage {
        wire::ConfirmationPage {
            title: self.title.to_map(),
            message1: self.message.as_ref().map(Text::to_map),
            image: self.image.clone().filter(|image| {
                let fits = image.len() <= MAX_IMAGE;
                if !fits {
                    warn!(
                        bytes = image.len(),
                        "a setup image over {MAX_IMAGE} characters is left out"
                    );
                }
                fits
            }),
            message2: self.footer.as_ref().map(Text::to_map),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn field(field: impl Into<Field>) -> Value {
        serde_json::to_value(field.into().0).unwrap()
    }

    #[test]
    fn text_fields() {
        assert_eq!(
            field(Field::text("address", "IP address")),
            json!({ "id": "address", "label": { "en": "IP address" }, "field": { "text": {} } })
        );
        assert_eq!(
            field(
                Field::text("address", "IP")
                    .value("10.0.0.5")
                    .pattern("^[0-9.]+$")
            )["field"],
            json!({ "text": { "value": "10.0.0.5", "regex": "^[0-9.]+$" } })
        );
        assert_eq!(
            field(Field::password("pin", "PIN").pattern("^[0-9]{4}$"))["field"],
            json!({ "password": { "regex": "^[0-9]{4}$" } })
        );
        assert_eq!(
            field(
                Field::textarea("notes", "Notes")
                    .value("a\nb")
                    .pattern("ignored")
            )["field"],
            json!({ "textarea": { "value": "a\nb" } })
        );
    }

    #[test]
    fn number_fields() {
        assert_eq!(
            field(Field::number("port", "Port", 8080))["field"],
            json!({ "number": { "value": 8080 } })
        );
        let delay = Field::number("delay", "Delay", 2.5)
            .min(0)
            .max(10)
            .steps(0.5)
            .decimals(1)
            .unit(Text::en("s").with("de", "Sek."));
        assert_eq!(
            field(delay)["field"],
            json!({ "number": {
                "value": 2.5, "min": 0.0, "max": 10.0, "steps": 0.5, "decimals": 1,
                "unit": { "en": "s", "de": "Sek." }
            } })
        );
    }

    #[test]
    fn numbers_a_page_cannot_carry_are_left_out_or_limited() {
        let odd = Field::number("n", "N", f64::NAN)
            .min(f64::NEG_INFINITY)
            .max(1e12);
        assert_eq!(
            field(odd)["field"],
            json!({ "number": { "value": 0, "max": i32::MAX } })
        );
        let float = Field::number("n", "N", 1e300).decimals(2);
        assert_eq!(
            field(float)["field"],
            json!({ "number": { "value": 0.0, "decimals": 2 } })
        );
        // With 0 out of the range, the value that cannot be sent is the nearest limit.
        let above = Field::number("n", "N", f64::NAN).min(5.0).max(10.0);
        assert_eq!(
            field(above)["field"],
            json!({ "number": { "value": 5, "min": 5, "max": 10 } })
        );
        let below = Field::number("n", "N", f64::INFINITY)
            .min(-10.0)
            .max(-2.5)
            .decimals(1);
        assert_eq!(
            field(below)["field"],
            json!({ "number": { "value": -2.5, "min": -10.0, "max": -2.5, "decimals": 1 } })
        );
    }

    #[test]
    fn an_image_that_is_too_large_is_left_out() {
        let fits = "a".repeat(MAX_IMAGE);
        assert_eq!(
            Confirmation::new("P").image(fits.clone()).to_wire().image,
            Some(fits)
        );
        let large = Confirmation::new("P").image("a".repeat(MAX_IMAGE + 1));
        assert_eq!(large.to_wire().image, None);
    }

    #[test]
    fn checkbox_dropdown_and_label() {
        assert_eq!(
            field(Field::checkbox("tls", "Use TLS", true))["field"],
            json!({ "checkbox": { "value": true } })
        );
        let rooms = [("living", "Living room"), ("kitchen", "Kitchen")];
        assert_eq!(
            field(Field::dropdown("room", "Room", rooms).selected("kitchen"))["field"],
            json!({ "dropdown": {
                "value": "kitchen",
                "items": [
                    { "id": "living", "label": { "en": "Living room" } },
                    { "id": "kitchen", "label": { "en": "Kitchen" } }
                ]
            } })
        );
        // Without a selected item, the first is.
        assert_eq!(
            field(Field::dropdown("room", "Room", rooms))["field"]["dropdown"]["value"],
            "living"
        );
        let none: [(&str, &str); 0] = [];
        assert_eq!(
            field(Field::dropdown("room", "Room", none))["field"]["dropdown"]["value"],
            Value::Null
        );
        assert_eq!(
            field(Field::label("info", "Note", "Read this."))["field"],
            json!({ "label": { "value": { "en": "Read this." } } })
        );
    }

    #[test]
    fn a_form_is_a_settings_page() {
        let form = Form::new("Settings")
            .id("settings")
            .field(Field::text("a", "A"))
            .field(Field::checkbox("b", "B", false));
        let page = serde_json::to_value(form.to_wire()).unwrap();
        assert_eq!(page["title"], json!({ "en": "Settings" }));
        let ids: Vec<_> = page["settings"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| &s["id"])
            .collect();
        assert_eq!(ids, ["a", "b"]);
        assert_eq!(form.page_id(), Some("settings"));
        assert_eq!(page.get("id"), None);

        // The message for a Remote that cannot show an error comes first.
        let page = serde_json::to_value(form.with_message("Wrong PIN".into()).to_wire()).unwrap();
        assert_eq!(
            page["settings"][0]["field"],
            json!({ "label": { "value": { "en": "Wrong PIN" } } })
        );
        assert_eq!(page["settings"].as_array().unwrap().len(), 3);
    }

    #[test]
    fn a_confirmation_page() {
        let page = Confirmation::new("Pairing").to_wire();
        assert_eq!(
            serde_json::to_value(page).unwrap(),
            json!({ "title": { "en": "Pairing" } })
        );
        let page = Confirmation::new("Pairing")
            .message("Press the button.")
            .image("aGVsbG8=")
            .footer("It is on the back.")
            .to_wire();
        assert_eq!(
            serde_json::to_value(page).unwrap(),
            json!({
                "title": { "en": "Pairing" },
                "message1": { "en": "Press the button." },
                "image": "aGVsbG8=",
                "message2": { "en": "It is on the back." }
            })
        );
    }

    #[test]
    fn the_error_of_a_confirmation_is_sent_apart() {
        let mut page = Confirmation::new("Pairing").id("link").error("Not pressed");
        assert_eq!(page.page_id(), Some("link"));
        assert_eq!(page.take_error(), Some(Text::en("Not pressed")));
        assert_eq!(page.take_error(), None);
        assert_eq!(page.to_wire().message1, None);
    }

    #[test]
    fn the_message_for_an_older_remote_is_at_the_top() {
        let page = Confirmation::new("Pairing").with_message("Not pressed".into());
        assert_eq!(
            serde_json::to_value(page.to_wire()).unwrap()["message1"],
            json!({ "en": "Not pressed" })
        );
        let page = Confirmation::new("Pairing")
            .message(Text::en("Press it.").with("de", "Drücken."))
            .with_message("Not pressed".into());
        assert_eq!(
            serde_json::to_value(page.to_wire()).unwrap()["message1"],
            json!({ "en": "Not pressed\n\nPress it.", "de": "Not pressed\n\nDrücken." })
        );
    }
}
