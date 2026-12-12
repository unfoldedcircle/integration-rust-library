//! Checks of the option rules the entity documentation states, for [`EntityKind::validate`],
//! and numbers that a Remote cannot show.
//!
//! [`EntityKind::validate`]: super::EntityKind::validate

use std::ops::RangeInclusive;

use serde_json::{Map, Value};
use tracing::warn;

/// A number for an option. A number that is not finite becomes its text, so that
/// [`numbers`] rejects the definition instead of sending `null`, which can mean "not set".
pub(crate) fn option_number(value: f64) -> Value {
    serde_json::Number::from_f64(value)
        .map_or_else(|| Value::String(value.to_string()), Value::Number)
}

/// A number for an attribute, or `None` with a warning if it is not finite: a Remote cannot
/// show it, and `null` means "no value".
pub(crate) fn attribute_number(attribute: &str, value: f64) -> Option<Value> {
    let number = serde_json::Number::from_f64(value).map(Value::Number);
    if number.is_none() {
        warn!(attribute, %value, "an attribute that is not a finite number is left out");
    }
    number
}

/// The options that are set must be numbers.
pub(crate) fn numbers(options: &Map<String, Value>, names: &[&str]) -> Result<(), String> {
    for name in names {
        match options.get(*name) {
            None | Some(Value::Null | Value::Number(_)) => {}
            Some(value) => return Err(format!("options.{name} is not a finite number: {value}")),
        }
    }
    Ok(())
}

/// An option that is set must be a number of at least `min`.
pub(crate) fn at_least(options: &Map<String, Value>, name: &str, min: f64) -> Result<(), String> {
    match options.get(name).and_then(Value::as_f64) {
        Some(value) if value < min => Err(format!(
            "options.{name} is {value}, at least {min} is needed"
        )),
        _ => Ok(()),
    }
}

/// An option that is set must be a whole number in the range.
pub(crate) fn integer_in(
    options: &Map<String, Value>,
    name: &str,
    range: RangeInclusive<u64>,
) -> Result<(), String> {
    match options.get(name).and_then(Value::as_u64) {
        Some(value) if !range.contains(&value) => Err(format!(
            "options.{name} is {value}, it must be from {} to {}",
            range.start(),
            range.end()
        )),
        _ => Ok(()),
    }
}

/// The names in a list option must be simple command names: up to 20 characters, uppercase
/// letters, digits and `/_.:+#*°@%()?-`.
pub(crate) fn command_names(options: &Map<String, Value>, name: &str) -> Result<(), String> {
    let Some(names) = options.get(name).and_then(Value::as_array) else {
        return Ok(());
    };
    for command in names.iter().filter_map(Value::as_str) {
        let allowed =
            |c: char| c.is_ascii_uppercase() || c.is_ascii_digit() || "/_.:+#*°@%()?-".contains(c);
        if command.is_empty() || command.chars().count() > 20 || !command.chars().all(allowed) {
            return Err(format!(
                "options.{name}: `{command}` is not a valid command name"
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn options(value: Value) -> Map<String, Value> {
        value.as_object().unwrap().clone()
    }

    #[test]
    fn numbers_that_are_not_finite() {
        assert_eq!(option_number(1.5), json!(1.5));
        assert_eq!(option_number(f64::NAN), json!("NaN"));
        assert_eq!(attribute_number("value", f64::INFINITY), None);
        assert_eq!(attribute_number("value", 2.0), Some(json!(2.0)));

        let set = options(json!({ "min": null, "max": 3, "step": option_number(f64::NAN) }));
        assert!(numbers(&set, &["min", "max"]).is_ok());
        let error = numbers(&set, &["min", "max", "step"]).unwrap_err();
        assert_eq!(error, "options.step is not a finite number: \"NaN\"");
    }

    #[test]
    fn ranges_and_names() {
        let set = options(json!({ "steps": 1, "step": 0.05, "commands": ["ZONE_2", "Bad"] }));
        assert!(integer_in(&set, "steps", 2..=100).is_err());
        assert!(integer_in(&set, "other", 2..=100).is_ok());
        assert!(at_least(&set, "step", 0.1).is_err());
        assert!(at_least(&set, "step", 0.01).is_ok());
        let error = command_names(&set, "commands").unwrap_err();
        assert!(error.contains("`Bad`"), "{error}");
        let set =
            options(json!({ "commands": ["ZONE2_ON", "A/B:C°(1)?", "123456789012345678901"] }));
        assert!(
            command_names(&set, "commands")
                .unwrap_err()
                .contains("123456789012345678901")
        );
    }
}
