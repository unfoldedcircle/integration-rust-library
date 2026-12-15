//! The parameters of a command, checked.

use std::ops::RangeInclusive;

use serde_json::{Map, Value};
use tracing::warn;

use super::CommandError;

/// The parameters a Remote sent with a command. A parameter of the wrong type or outside its
/// range is an error that names the parameter; parameters a kind does not ask for are ignored.
pub(crate) struct Params(Map<String, Value>);

impl Params {
    pub(crate) fn new(params: Map<String, Value>) -> Self {
        Self(params)
    }

    fn get(&self, name: &str) -> Option<&Value> {
        // `null` is how some clients say "not set".
        self.0.get(name).filter(|value| !value.is_null())
    }

    fn invalid(name: &str) -> CommandError {
        CommandError::BadRequest(format!("invalid parameter: {name}"))
    }

    fn missing(name: &str) -> CommandError {
        CommandError::BadRequest(format!("missing parameter: {name}"))
    }

    /// A whole number in the range. A float without a fraction counts as whole.
    pub(crate) fn integer<T: TryFrom<i64>>(
        &self,
        name: &str,
        range: RangeInclusive<i64>,
    ) -> Result<Option<T>, CommandError> {
        let Some(value) = self.get(name) else {
            return Ok(None);
        };
        let whole = value.as_i64().or_else(|| {
            let float = value.as_f64().filter(|float| float.fract() == 0.0)?;
            // Out of the range of `i64` is out of every range asked for.
            (float.abs() < 1e15).then_some(float as i64)
        });
        let in_range = whole.filter(|whole| range.contains(whole));
        let converted = in_range.and_then(|whole| T::try_from(whole).ok());
        converted.map(Some).ok_or_else(|| Self::invalid(name))
    }

    /// A whole number of at least 0, at most `max`: a larger one, however large, is taken as
    /// `max` with a warning. A value over a limit is a Remote's mistake, not the user's, so
    /// the command still runs. A float without a fraction counts as whole.
    pub(crate) fn at_most(&self, name: &str, max: i64) -> Result<Option<i64>, CommandError> {
        let Some(value) = self.get(name) else {
            return Ok(None);
        };
        let whole = value
            .as_f64()
            .filter(|n| n.is_finite() && n.fract() == 0.0 && *n >= 0.0);
        let Some(whole) = whole else {
            return Err(Self::invalid(name));
        };
        // The limits are far below where a float loses whole numbers.
        #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
        if whole > max as f64 {
            warn!(%value, max, "`{name}` of a command is over the limit");
            Ok(Some(max))
        } else {
            Ok(Some(whole as i64))
        }
    }

    pub(crate) fn number(&self, name: &str) -> Result<Option<f64>, CommandError> {
        let Some(value) = self.get(name) else {
            return Ok(None);
        };
        value.as_f64().map(Some).ok_or_else(|| Self::invalid(name))
    }

    pub(crate) fn text(&self, name: &str) -> Result<Option<&str>, CommandError> {
        let Some(value) = self.get(name) else {
            return Ok(None);
        };
        value.as_str().map(Some).ok_or_else(|| Self::invalid(name))
    }

    /// A list of texts.
    pub(crate) fn texts(&self, name: &str) -> Result<Option<Vec<String>>, CommandError> {
        let Some(value) = self.get(name) else {
            return Ok(None);
        };
        let texts = value.as_array().and_then(|items| {
            let texts = items.iter().map(|item| item.as_str().map(str::to_owned));
            texts.collect::<Option<Vec<String>>>()
        });
        texts.map(Some).ok_or_else(|| Self::invalid(name))
    }

    pub(crate) fn flag(&self, name: &str) -> Result<Option<bool>, CommandError> {
        let Some(value) = self.get(name) else {
            return Ok(None);
        };
        value.as_bool().map(Some).ok_or_else(|| Self::invalid(name))
    }

    pub(crate) fn required_integer<T: TryFrom<i64>>(
        &self,
        name: &str,
        range: RangeInclusive<i64>,
    ) -> Result<T, CommandError> {
        self.integer(name, range)?
            .ok_or_else(|| Self::missing(name))
    }

    pub(crate) fn required_number(&self, name: &str) -> Result<f64, CommandError> {
        self.number(name)?.ok_or_else(|| Self::missing(name))
    }

    pub(crate) fn required_text(&self, name: &str) -> Result<&str, CommandError> {
        self.text(name)?.ok_or_else(|| Self::missing(name))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use serde_json::json;

    use super::*;

    /// The parameters of a command in a test.
    pub(crate) fn map(params: Value) -> Map<String, Value> {
        params.as_object().expect("a JSON object").clone()
    }

    fn params(params: Value) -> Params {
        Params::new(map(params))
    }

    fn invalid(name: &str) -> CommandError {
        CommandError::BadRequest(format!("invalid parameter: {name}"))
    }

    fn missing(name: &str) -> CommandError {
        CommandError::BadRequest(format!("missing parameter: {name}"))
    }

    #[test]
    fn whole_numbers_up_to_a_limit() {
        let p = params(json!({
            "small": 5, "whole": 5.0, "max": 10, "over": 11, "huge": u64::MAX, "float": 1e15,
            "negative": -1, "fraction": 1.5, "text": "1", "null": null
        }));
        assert_eq!(p.at_most("small", 10), Ok(Some(5)));
        assert_eq!(p.at_most("whole", 10), Ok(Some(5)));
        assert_eq!(p.at_most("max", 10), Ok(Some(10)));
        for name in ["over", "huge", "float"] {
            assert_eq!(p.at_most(name, 10), Ok(Some(10)), "{name}");
        }
        assert_eq!(p.at_most("absent", 10), Ok(None));
        assert_eq!(p.at_most("null", 10), Ok(None));
        for name in ["negative", "fraction", "text"] {
            assert_eq!(p.at_most(name, 10), Err(invalid(name)), "{name}");
        }
    }

    #[test]
    fn integers() {
        let p = params(
            json!({ "a": 128, "whole": 128.0, "low": -1, "high": 256, "fraction": 1.5, "text": "1", "null": null }),
        );
        assert_eq!(p.integer::<u8>("a", 0..=255), Ok(Some(128)));
        assert_eq!(p.integer::<u8>("whole", 0..=255), Ok(Some(128)));
        assert_eq!(p.integer::<u8>("absent", 0..=255), Ok(None));
        assert_eq!(p.integer::<u8>("null", 0..=255), Ok(None));
        for name in ["low", "high", "fraction", "text"] {
            assert_eq!(p.integer::<u8>(name, 0..=255), Err(invalid(name)));
        }
        // The range is narrower than the type, and the type narrower than the range.
        assert_eq!(p.integer::<u8>("a", 0..=100), Err(invalid("a")));
        assert_eq!(p.integer::<u8>("high", 0..=1000), Err(invalid("high")));
        assert_eq!(p.required_integer::<u16>("high", 0..=360), Ok(256));
        assert_eq!(
            p.required_integer::<u8>("absent", 0..=255),
            Err(missing("absent"))
        );
        let huge = params(json!({ "a": 1e300 }));
        assert_eq!(huge.integer::<u8>("a", 0..=255), Err(invalid("a")));
    }

    #[test]
    fn numbers_texts_and_flags() {
        let p = params(json!({ "n": 21.5, "i": 3, "t": "HDMI 2", "f": false }));
        assert_eq!(p.number("n"), Ok(Some(21.5)));
        assert_eq!(p.number("i"), Ok(Some(3.0)));
        assert_eq!(p.number("absent"), Ok(None));
        assert_eq!(p.number("t"), Err(invalid("t")));
        assert_eq!(p.required_number("n"), Ok(21.5));
        assert_eq!(p.required_number("absent"), Err(missing("absent")));

        assert_eq!(p.text("t"), Ok(Some("HDMI 2")));
        assert_eq!(p.text("absent"), Ok(None));
        assert_eq!(p.text("n"), Err(invalid("n")));
        assert_eq!(p.required_text("t"), Ok("HDMI 2"));
        assert_eq!(p.required_text("absent"), Err(missing("absent")));

        let lists = params(json!({ "l": ["1", "ENTER"], "mixed": ["1", 2], "t": "1" }));
        assert_eq!(
            lists.texts("l"),
            Ok(Some(vec!["1".to_owned(), "ENTER".to_owned()]))
        );
        assert_eq!(lists.texts("absent"), Ok(None));
        assert_eq!(lists.texts("mixed"), Err(invalid("mixed")));
        assert_eq!(lists.texts("t"), Err(invalid("t")));

        assert_eq!(p.flag("f"), Ok(Some(false)));
        assert_eq!(p.flag("absent"), Ok(None));
        assert_eq!(p.flag("t"), Err(invalid("t")));
    }

    /// `null` is "not set" for every kind of parameter, and a value of another JSON type is
    /// invalid: a list, an object, or another scalar.
    #[test]
    fn null_and_values_of_the_wrong_type() {
        let p = params(json!({
            "null": null, "list": [1], "texts": ["a"], "object": { "a": 1 },
            "flag": true, "text": "a", "number": 1.5, "whole": 1
        }));
        type Read<'a> = Box<dyn Fn(&str) -> Result<bool, CommandError> + 'a>;
        // Per accessor: whether it read a value, and the keys of a valid value.
        let accessors: [(&str, Read<'_>, &[&str]); 6] = [
            (
                "integer",
                Box::new(|n| Ok(p.integer::<u8>(n, 0..=255)?.is_some())),
                &["whole"],
            ),
            (
                "at_most",
                Box::new(|n| Ok(p.at_most(n, 10)?.is_some())),
                &["whole"],
            ),
            (
                "number",
                Box::new(|n| Ok(p.number(n)?.is_some())),
                &["number", "whole"],
            ),
            ("text", Box::new(|n| Ok(p.text(n)?.is_some())), &["text"]),
            ("texts", Box::new(|n| Ok(p.texts(n)?.is_some())), &["texts"]),
            ("flag", Box::new(|n| Ok(p.flag(n)?.is_some())), &["flag"]),
        ];
        let keys = ["list", "texts", "object", "flag", "text", "number", "whole"];
        for (accessor, read, valid) in &accessors {
            assert_eq!(read("null"), Ok(false), "{accessor} null");
            for key in keys {
                let expected = if valid.contains(&key) {
                    Ok(true)
                } else {
                    Err(invalid(key))
                };
                assert_eq!(read(key), expected, "{accessor} {key}");
            }
        }
        // A required parameter that is `null` is missing.
        assert_eq!(p.required_text("null"), Err(missing("null")));
        assert_eq!(p.required_number("null"), Err(missing("null")));
        assert_eq!(
            p.required_integer::<u8>("null", 0..=255),
            Err(missing("null"))
        );
    }
}
