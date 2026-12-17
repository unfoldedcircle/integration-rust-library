//! Texts in several languages.

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};

/// A text in one or more languages, as the Remote shows it in the language of the user.
///
/// A language is named by its code: two lowercase letters, optionally followed by an underscore
/// and a country code, for example `en`, `de` or `de_CH`. Always provide English: the Remote
/// falls back to it.
///
/// A string converts into an English text:
///
/// ```
/// use ucr_integration::Text;
///
/// let name: Text = "Living room".into();
/// assert_eq!(name.get("en"), Some("Living room"));
///
/// let name = Text::en("Living room").with("de", "Wohnzimmer");
/// assert_eq!(name.get("de"), Some("Wohnzimmer"));
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Text(BTreeMap<String, String>);

impl Text {
    /// A text in English.
    pub fn en(text: impl Into<String>) -> Self {
        Self::default().with("en", text)
    }

    /// Adds the text in another language, or replaces it.
    #[must_use]
    pub fn with(mut self, language: impl Into<String>, text: impl Into<String>) -> Self {
        self.0.insert(language.into(), text.into());
        self
    }

    /// The text in the given language, if there is one.
    pub fn get(&self, language: &str) -> Option<&str> {
        self.0.get(language).map(String::as_str)
    }

    /// Whether there is no text in any language.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The English text, or else the text in any language.
    pub(crate) fn any(&self) -> Option<&str> {
        self.get("en")
            .or_else(|| self.0.values().next().map(String::as_str))
    }

    /// The text made from this one in each of its languages.
    pub(crate) fn map(&self, f: impl Fn(&str) -> String) -> Text {
        Text(
            self.0
                .iter()
                .map(|(code, text)| (code.clone(), f(text)))
                .collect(),
        )
    }

    /// This text with another one below it, in every language of either. A language one of
    /// them does not have takes its English text, or else its text in any language.
    pub(crate) fn above(&self, below: &Text) -> Text {
        let text = |text: &Text, language: &str| {
            let found = text.get(language).or_else(|| text.any());
            found.unwrap_or_default().to_owned()
        };
        let languages = self.0.keys().chain(below.0.keys());
        let joined = languages.map(|language| {
            let joined = format!("{}\n\n{}", text(self, language), text(below, language));
            (language.clone(), joined)
        });
        Text(joined.collect())
    }

    /// The first language key that is not a valid language code of the Integration API. Valid
    /// codes are two lowercase letters with an optional region, such as `en` or `de_CH`.
    pub(crate) fn invalid_language(&self) -> Option<&str> {
        let valid = |key: &str| {
            let (language, region) = key.split_once('_').unwrap_or((key, ""));
            let word = |c: char| c.is_alphanumeric() || c == '_';
            language.len() == 2
                && language.chars().all(|c| c.is_ascii_lowercase())
                && (!key.contains('_') || (!region.is_empty() && region.chars().all(word)))
        };
        self.0.keys().map(String::as_str).find(|key| !valid(key))
    }

    /// The form of the text in the `uc_api` types.
    pub(crate) fn to_map(&self) -> HashMap<String, String> {
        let texts = self.0.iter();
        texts
            .map(|(language, text)| (language.clone(), text.clone()))
            .collect()
    }
}

impl From<&str> for Text {
    fn from(text: &str) -> Self {
        Self::en(text)
    }
}

impl From<String> for Text {
    fn from(text: String) -> Self {
        Self::en(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_keys_are_codes() {
        assert_eq!(Text::en("x").with("de_CH", "y").invalid_language(), None);
        assert_eq!(Text::en("x").with("pt_BR", "y").invalid_language(), None);
        for key in ["english", "EN", "de-CH", "de_", "e"] {
            assert_eq!(Text::en("x").with(key, "y").invalid_language(), Some(key));
        }
    }

    #[test]
    fn a_string_is_english() {
        let text: Text = "Hello".into();
        assert_eq!(text, Text::en("Hello"));
        assert_eq!(text.get("en"), Some("Hello"));
        assert_eq!(text.get("de"), None);
        assert!(!text.is_empty());
        assert!(Text::default().is_empty());
    }

    #[test]
    fn with_adds_and_replaces() {
        let text = Text::en("Hello").with("de", "Hallo").with("en", "Hi");
        assert_eq!(text.get("en"), Some("Hi"));
        assert_eq!(text.get("de"), Some("Hallo"));
    }

    #[test]
    fn above_joins_in_every_language() {
        let top = Text::en("Error").with("fr", "Erreur");
        let below = Text::en("Text").with("de", "Text DE");
        let joined = top.above(&below);
        assert_eq!(joined.get("en"), Some("Error\n\nText"));
        assert_eq!(joined.get("de"), Some("Error\n\nText DE"));
        assert_eq!(joined.get("fr"), Some("Erreur\n\nText"));
    }

    #[test]
    fn json_is_a_language_map() {
        let text = Text::en("Hello").with("de", "Hallo");
        let json = serde_json::to_value(&text).unwrap();
        assert_eq!(json, serde_json::json!({ "de": "Hallo", "en": "Hello" }));
        assert_eq!(serde_json::from_value::<Text>(json).unwrap(), text);
    }
}
