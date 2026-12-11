//! What the user entered.

use std::collections::HashMap;
use std::fmt;
use std::str::FromStr;

use super::SetupError;

/// The values the user entered on a page, by the id of the field.
///
/// The Remote sends every value as text: a number as its digits, a checkbox as `true` or
/// `false`, a dropdown as the id of the selected item.
///
/// The values are often secrets. They are not printed by the `Debug` implementation, and a
/// driver should not log them either.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct InputValues(HashMap<String, String>);

impl InputValues {
    pub(crate) fn new(values: HashMap<String, String>) -> Self {
        Self(values)
    }

    /// The value of a field, if the page had it.
    pub fn get(&self, id: &str) -> Option<&str> {
        self.0.get(id).map(String::as_str)
    }

    /// The value of a field.
    ///
    /// # Errors
    ///
    /// An invalid-input [`SetupError`] that names the field, if there is no value for it.
    pub fn text(&self, id: &str) -> Result<&str, SetupError> {
        self.get(id)
            .ok_or_else(|| SetupError::invalid_input(format!("missing value: {id}")))
    }

    /// The value of a field, parsed. Spaces around the value are ignored.
    ///
    /// ```
    /// # use ucr_integration::setup::{InputValues, SetupError};
    /// # fn example(input: InputValues) -> Result<(), SetupError> {
    /// let port: u16 = input.parse("port")?;
    /// let address: std::net::IpAddr = input.parse("address")?;
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// An invalid-input [`SetupError`] that names the field, if there is no value for it or it
    /// cannot be parsed. The error does not contain the value.
    pub fn parse<T: FromStr>(&self, id: &str) -> Result<T, SetupError> {
        let parsed = self.text(id)?.trim().parse();
        parsed.map_err(|_| SetupError::invalid_input(format!("invalid value: {id}")))
    }

    /// Whether a checkbox is checked. A field that is missing is not.
    pub fn checked(&self, id: &str) -> bool {
        self.get(id) == Some("true")
    }

    /// The ids and values of all fields, in no particular order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.0
            .iter()
            .map(|(id, value)| (id.as_str(), value.as_str()))
    }
}

impl fmt::Debug for InputValues {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // The ids only: the values may be secrets.
        let mut ids: Vec<_> = self.0.keys().collect();
        ids.sort();
        f.debug_tuple("InputValues").field(&ids).finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::setup::SetupErrorKind;

    fn values() -> InputValues {
        let values = [
            ("address", "10.0.0.5"),
            ("port", " 8080 "),
            ("tls", "true"),
            ("pin", "s3cret"),
        ];
        InputValues::new(
            values
                .map(|(id, value)| (id.to_owned(), value.to_owned()))
                .into(),
        )
    }

    #[test]
    fn reading_values() {
        let values = values();
        assert_eq!(values.get("address"), Some("10.0.0.5"));
        assert_eq!(values.get("nothing"), None);
        assert_eq!(values.text("address").unwrap(), "10.0.0.5");
        assert_eq!(values.parse::<u16>("port").unwrap(), 8080);
        assert!(values.checked("tls"));
        assert!(!values.checked("address") && !values.checked("nothing"));
        assert_eq!(values.iter().count(), 4);
    }

    #[test]
    fn errors_name_the_field_and_not_the_value() {
        let values = values();
        let missing = values.text("nothing").unwrap_err();
        assert_eq!(missing.kind(), SetupErrorKind::InvalidInput);
        assert_eq!(missing.to_string(), "invalid input: missing value: nothing");

        let invalid = values.parse::<u16>("pin").unwrap_err();
        assert_eq!(invalid.to_string(), "invalid input: invalid value: pin");
    }

    #[test]
    fn debug_shows_no_values() {
        let text = format!("{:?}", values());
        assert_eq!(text, r#"InputValues(["address", "pin", "port", "tls"])"#);
    }
}
