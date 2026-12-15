//! Texts for the user from catalogs of translations.
//!
//! A [`Text`] has an entry per language, and a Remote shows the one of its user. Writing
//! each language in code does not scale to the languages a Remote supports. A [`Catalog`]
//! reads the texts from one JSON document per language instead, named by the language code
//! of the Remote, and gives a `Text` with every language for a key:
//!
//! ```text
//! locales/en_US.json   { "pairing": { "title": "Pairing", "pin": "PIN shown on {device}" } }
//! locales/de_DE.json   { "pairing": { "title": "Koppeln", "pin": "PIN auf {device}" } }
//! ```
//!
//! ```
//! use ucr_integration::i18n::{Args, Catalog};
//!
//! # fn example() -> Result<(), ucr_integration::i18n::CatalogError> {
//! # let (english, german) = (r#"{ "pairing": { "title": "Pairing", "pin": "PIN shown on {device}" } }"#,
//! #     r#"{ "pairing": { "title": "Koppeln", "pin": "PIN auf {device}" } }"#);
//! // Documents that are part of the binary. `english` is
//! // `include_str!("../locales/en_US.json")`, for example.
//! let texts = Catalog::builder()
//!     .language("en_US", english)
//!     .language("de_DE", german)
//!     .build()?;
//!
//! let title = texts.text("pairing.title");
//! assert_eq!(title.get("de_DE"), Some("Koppeln"));
//! let label = texts.format("pairing.pin", &Args::new().with("device", "TV"));
//! assert_eq!(label.get("en"), Some("PIN shown on TV"));
//! # Ok(())
//! # }
//! # example().unwrap();
//! ```
//!
//! [`Catalog::from_dir`] reads every document of a directory when the driver starts, so a
//! translation is added by adding a file.
//!
//! # The documents
//!
//! - **One document per language**, named by its code: two lowercase letters, optionally an
//!   underscore and a country (`en_US`, `de_DE`, `de_CH`). English (`en_US` unless
//!   [set](CatalogBuilder::fallback)) is the source and has to have every key.
//! - **Keys** are the names of the JSON object, nested as deep as wanted and addressed with
//!   dots: `pairing.title`.
//! - **A value is ICU MessageFormat**, the format translation services edit. A parameter is
//!   `{name}`. A plural is one key with the forms of the language:
//!   `{count, plural, one {# device} other {# devices}}`; a language with more forms, such
//!   as Polish, has `few` and `many` too, and `#` is the number. An apostrophe before a
//!   brace quotes it (`'{'`); write `''` for an apostrophe there.
//!
//! This is the form the translation service SimpleLocalize exchanges as "single language
//! JSON", and the one the web configurator of the Remote uses.
//!
//! # What a text contains
//!
//! An entry for each language that has the key, under the name of its document, and the
//! English text under `en`, where every Remote ends when it has no better entry. A language
//! that lacks a key has no entry, and the Remote falls back by its own rules.
//!
//! A key that English lacks gives the key itself as the text, and a warning in the log: a
//! page in front of a user is not failed for a missing text.

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use formatjs_icu_messageformat::{IcuMessageFormat, Value as IcuValue};
use serde_json::Value;
use tracing::warn;

use crate::Text;

/// The language whose document has every key, unless a catalog names another.
const FALLBACK: &str = "en_US";
/// Where a text has its fallback: the entry every Remote ends at.
const ENGLISH: &str = "en";

/// The documents of the library, from its directory `locales`: `(language, JSON)`.
const LIBRARY_DOCUMENTS: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/locales.rs"));

/// Why a catalog could not be read.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum CatalogError {
    /// A directory or a document could not be read.
    #[error("cannot read {path}: {source}")]
    Io {
        /// The directory or the document.
        path: PathBuf,
        /// The error of the operating system.
        #[source]
        source: std::io::Error,
    },
    /// A document is not JSON, or not a JSON object.
    #[error("the document of {language} is not a JSON object: {problem}")]
    Json {
        /// The language of the document.
        language: String,
        /// What is wrong with it.
        problem: String,
    },
    /// A value of a document is neither a text nor an object of texts.
    #[error("the value of `{key}` in {language} is not a text")]
    Value {
        /// The language of the document.
        language: String,
        /// The key of the value.
        key: String,
    },
    /// A text is not valid ICU MessageFormat.
    #[error("the text of `{key}` in {language} is not valid: {problem}")]
    Message {
        /// The language of the document.
        language: String,
        /// The key of the text.
        key: String,
        /// What is wrong with it.
        problem: String,
    },
    /// The name of a document is not a language code such as `en_US` or `de`, or not a
    /// language the formatter knows.
    #[error("`{0}` is not a language code")]
    Language(String),
    /// The catalog has no document for its fallback language.
    #[error("no document for the fallback language {0}")]
    NoFallback(String),
}

/// A value for a parameter of a text: a text, a whole number or a number with a fraction.
/// Made with `into()` by [`Args::with`].
#[derive(Debug, Clone, PartialEq)]
pub struct Arg(ArgValue);

#[derive(Debug, Clone, PartialEq)]
enum ArgValue {
    Text(String),
    Integer(i64),
    Number(f64),
}

impl From<&str> for Arg {
    fn from(text: &str) -> Self {
        Self(ArgValue::Text(text.to_owned()))
    }
}

impl From<String> for Arg {
    fn from(text: String) -> Self {
        Self(ArgValue::Text(text))
    }
}

impl From<f64> for Arg {
    fn from(number: f64) -> Self {
        Self(ArgValue::Number(number))
    }
}

macro_rules! arg_from_integer {
    ($($integer:ty),*) => {$(
        impl From<$integer> for Arg {
            fn from(number: $integer) -> Self {
                Self(ArgValue::Integer(i64::from(number)))
            }
        }
    )*};
}
arg_from_integer!(i8, i16, i32, i64, u8, u16, u32);

impl From<usize> for Arg {
    /// A count. One beyond the range of the formatter is given as the largest it has.
    fn from(number: usize) -> Self {
        Self(ArgValue::Integer(i64::try_from(number).unwrap_or(i64::MAX)))
    }
}

/// The values for the parameters of a text.
///
/// ```
/// use ucr_integration::i18n::Args;
///
/// let args = Args::new().with("count", 3).with("room", "Kitchen");
/// ```
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Args(Vec<(String, Arg)>);

impl Args {
    /// No values.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds the value of the parameter `name`. A number chooses the form of a plural.
    #[must_use]
    pub fn with(mut self, name: impl Into<String>, value: impl Into<Arg>) -> Self {
        self.0.push((name.into(), value.into()));
        self
    }

    fn values(&self) -> HashMap<String, IcuValue> {
        let value = |arg: &Arg| match &arg.0 {
            ArgValue::Text(text) => IcuValue::String(text.clone()),
            ArgValue::Integer(number) => IcuValue::Integer(*number),
            ArgValue::Number(number) => IcuValue::Number(*number),
        };
        let values = self.0.iter();
        values
            .map(|(name, arg)| (name.clone(), value(arg)))
            .collect()
    }
}

/// The texts of one language.
struct Language {
    /// The language as the formatter names it: `de-DE`.
    locale: String,
    messages: HashMap<String, Arc<IcuMessageFormat>>,
}

struct Shared {
    /// By the name of their document, such as `de_DE`.
    languages: BTreeMap<String, Language>,
    /// The languages whose text is the English entry of a text, the first that has the key.
    fallbacks: Vec<String>,
}

/// The texts of a driver, or of the library, in all their languages. See the
/// [module](self).
///
/// A catalog is cheap to clone and can be used from any task.
#[derive(Clone)]
pub struct Catalog {
    shared: Arc<Shared>,
}

impl fmt::Debug for Catalog {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Catalog")
            .field("languages", &self.languages())
            .finish_non_exhaustive()
    }
}

impl Catalog {
    /// Starts a catalog from documents given in code or read from a directory.
    pub fn builder() -> CatalogBuilder {
        CatalogBuilder::default()
    }

    /// Reads the catalog from every `.json` document of a directory, each named by its
    /// language: `locales/en_US.json`. Call it when the driver starts: it reads files.
    ///
    /// # Errors
    ///
    /// A [`CatalogError`] if the directory or a document cannot be read, a document or a
    /// text is not valid, or there is no document for English (`en_US`).
    pub fn from_dir(path: impl AsRef<Path>) -> Result<Self, CatalogError> {
        Self::builder().dir(path).build()
    }

    /// The texts of the library itself: what it shows to a user without the driver's
    /// doing, such as the pages of the standard setup flow. Lay a catalog
    /// [over](Self::over) it to change single texts.
    pub fn library() -> Self {
        static LIBRARY: OnceLock<Catalog> = OnceLock::new();
        let read = || {
            let documents = LIBRARY_DOCUMENTS.iter();
            let builder = documents.fold(Self::builder(), |builder, (language, json)| {
                builder.language(*language, *json)
            });
            // A unit test reads the documents, so a broken one is not released.
            builder
                .build()
                .expect("the documents of the library are valid")
        };
        LIBRARY.get_or_init(read).clone()
    }

    /// The text of a key in every language that has it.
    pub fn text(&self, key: &str) -> Text {
        self.format(key, &Args::new())
    }

    /// The text of a key in every language that has it, with the values of its parameters.
    ///
    /// A language whose text cannot be made, because a value is missing for example, has
    /// no entry, and a warning is logged.
    pub fn format(&self, key: &str, args: &Args) -> Text {
        let values = args.values();
        let mut text = Text::default();
        for (code, language) in &self.shared.languages {
            let Some(message) = language.messages.get(key) else {
                continue;
            };
            match message.format_to_string(&language.locale, &values) {
                Ok(formatted) => text = text.with(code, formatted),
                Err(error) => warn!(key, language = code, %error, "a text cannot be made"),
            }
        }
        let fallbacks = self.shared.fallbacks.iter();
        let english = fallbacks.filter_map(|code| text.get(code)).next();
        match english.map(str::to_owned) {
            Some(english) => text.with(ENGLISH, english),
            None => {
                warn!(key, "no text for the key: the key is shown");
                text.with(ENGLISH, key)
            }
        }
    }

    /// This catalog laid over another: the languages and keys of both, with the texts of
    /// this one where both have a key.
    ///
    /// ```
    /// use ucr_integration::i18n::Catalog;
    ///
    /// # fn example() -> Result<(), ucr_integration::i18n::CatalogError> {
    /// let mine = Catalog::builder()
    ///     .language("en_US", r#"{ "setup": { "error": { "unexpected": "Please try again." } } }"#)
    ///     .build()?;
    /// let texts = mine.over(&Catalog::library());
    /// assert_eq!(texts.text("setup.error.unexpected").get("en"), Some("Please try again."));
    /// # Ok(())
    /// # }
    /// # example().unwrap();
    /// ```
    #[must_use]
    pub fn over(&self, base: &Catalog) -> Catalog {
        let mut languages: BTreeMap<String, Language> = BTreeMap::new();
        for catalog in [base, self] {
            for (code, language) in &catalog.shared.languages {
                let merged = languages.entry(code.clone()).or_insert_with(|| Language {
                    locale: language.locale.clone(),
                    messages: HashMap::new(),
                });
                let messages = language.messages.iter();
                merged
                    .messages
                    .extend(messages.map(|(key, message)| (key.clone(), message.clone())));
            }
        }
        let mut fallbacks = self.shared.fallbacks.clone();
        let more = base.shared.fallbacks.iter();
        fallbacks.extend(
            more.filter(|code| !self.shared.fallbacks.contains(code))
                .cloned(),
        );
        Catalog {
            shared: Arc::new(Shared {
                languages,
                fallbacks,
            }),
        }
    }

    /// The languages of the catalog, by the names of their documents.
    pub fn languages(&self) -> Vec<&str> {
        let languages = self.shared.languages.keys();
        languages.map(String::as_str).collect()
    }
}

/// Collects the documents of a [`Catalog`].
#[derive(Debug, Default)]
pub struct CatalogBuilder {
    documents: Vec<(String, String)>,
    dirs: Vec<PathBuf>,
    fallback: Option<String>,
}

impl CatalogBuilder {
    /// Adds the document of a language: its code, such as `en_US`, and its JSON. A later
    /// document of the same language adds to the earlier one and replaces its keys.
    #[must_use]
    pub fn language(mut self, code: impl Into<String>, json: impl Into<String>) -> Self {
        self.documents.push((code.into(), json.into()));
        self
    }

    /// Adds every `.json` document of a directory, each named by its language. The
    /// directory is read by [`build`](Self::build).
    #[must_use]
    pub fn dir(mut self, path: impl AsRef<Path>) -> Self {
        self.dirs.push(path.as_ref().to_owned());
        self
    }

    /// Sets the language that has every key and gives the English entry of a text. The
    /// default is `en_US`.
    #[must_use]
    pub fn fallback(mut self, code: impl Into<String>) -> Self {
        self.fallback = Some(code.into());
        self
    }

    /// Reads and checks the documents.
    ///
    /// # Errors
    ///
    /// A [`CatalogError`] that names the document, and the key where there is one.
    pub fn build(self) -> Result<Catalog, CatalogError> {
        let mut documents = self.documents;
        for dir in &self.dirs {
            documents.extend(read_dir(dir)?);
        }
        let mut languages: BTreeMap<String, Language> = BTreeMap::new();
        for (code, json) in documents {
            let locale = locale(&code)?;
            let language = languages.entry(code.clone()).or_insert_with(|| Language {
                locale,
                messages: HashMap::new(),
            });
            let invalid = |problem: String| CatalogError::Json {
                language: code.clone(),
                problem,
            };
            let document: Value =
                serde_json::from_str(json_text(&json)).map_err(|e| invalid(e.to_string()))?;
            let Value::Object(document) = document else {
                return Err(invalid("not an object".into()));
            };
            flatten(&code, "", document, &mut language.messages)?;
        }
        let fallback = self.fallback.unwrap_or_else(|| FALLBACK.to_owned());
        if !languages.contains_key(&fallback) {
            return Err(CatalogError::NoFallback(fallback));
        }
        Ok(Catalog {
            shared: Arc::new(Shared {
                languages,
                fallbacks: vec![fallback],
            }),
        })
    }
}

/// The text of a document without a byte order mark, which some editors write.
fn json_text(json: &str) -> &str {
    json.strip_prefix('\u{feff}').unwrap_or(json)
}

/// The documents of a directory, in the order of their names: `(language, JSON)`.
fn read_dir(dir: &Path) -> Result<Vec<(String, String)>, CatalogError> {
    let io = |path: &Path| {
        let path = path.to_owned();
        move |source| CatalogError::Io { path, source }
    };
    let mut paths = Vec::new();
    for entry in std::fs::read_dir(dir).map_err(io(dir))? {
        let path = entry.map_err(io(dir))?.path();
        if path
            .extension()
            .is_some_and(|extension| extension == "json")
        {
            paths.push(path);
        }
    }
    paths.sort();
    let document = |path: PathBuf| {
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        let json = std::fs::read_to_string(&path).map_err(io(&path))?;
        Ok((name.into_owned(), json))
    };
    paths.into_iter().map(document).collect()
}

/// The name of a language for the formatter (`de-DE`), from the name of its document
/// (`de_DE`), if it is a language code the formatter knows.
fn locale(code: &str) -> Result<String, CatalogError> {
    let not_a_language = || CatalogError::Language(code.to_owned());
    let (language, country) = match code.split_once('_') {
        Some((language, country)) => (language, Some(country)),
        None => (code, None),
    };
    let letters = |text: &str, lower: bool| {
        let case = |c: char| {
            if lower {
                c.is_ascii_lowercase()
            } else {
                c.is_ascii_uppercase()
            }
        };
        (2..=3).contains(&text.len()) && text.chars().all(case)
    };
    if !letters(language, true) || country.is_some_and(|country| !letters(country, false)) {
        return Err(not_a_language());
    }
    let locale = code.replace('_', "-");
    // The formatter has the last word: it has to have the rules of the language.
    let probe =
        IcuMessageFormat::try_new("{n, plural, other {#}}").map_err(|_| not_a_language())?;
    let one = HashMap::from([("n".to_owned(), IcuValue::Integer(1))]);
    probe
        .format_to_string(&locale, &one)
        .map_err(|_| not_a_language())?;
    Ok(locale)
}

/// Adds the texts of a JSON object, and of the objects in it, under dotted keys.
fn flatten(
    language: &str,
    prefix: &str,
    object: serde_json::Map<String, Value>,
    messages: &mut HashMap<String, Arc<IcuMessageFormat>>,
) -> Result<(), CatalogError> {
    for (name, value) in object {
        let key = if prefix.is_empty() {
            name
        } else {
            format!("{prefix}.{name}")
        };
        match value {
            Value::Object(nested) => flatten(language, &key, nested, messages)?,
            Value::String(text) => {
                let message =
                    IcuMessageFormat::try_new(&text).map_err(|error| CatalogError::Message {
                        language: language.to_owned(),
                        key: key.clone(),
                        problem: error.message.clone(),
                    })?;
                messages.insert(key, Arc::new(message));
            }
            _ => {
                return Err(CatalogError::Value {
                    language: language.to_owned(),
                    key,
                });
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENGLISH_DOCUMENT: &str = r#"{
        "title": "Pairing",
        "pairing": {
            "pin": "PIN shown on {device}",
            "found": "{count, plural, =0 {No device found} one {# device found} other {# devices found}}",
            "quoted": "It's '{'not'}' a parameter"
        }
    }"#;
    const GERMAN_DOCUMENT: &str = r#"{
        "title": "Koppeln",
        "pairing": { "pin": "PIN auf {device}" }
    }"#;
    const POLISH_DOCUMENT: &str = r#"{ "pairing": {
        "found": "{count, plural, one {# urządzenie} few {# urządzenia} many {# urządzeń} other {# urządzenia}}"
    } }"#;

    fn catalog() -> Catalog {
        Catalog::builder()
            .language("en_US", ENGLISH_DOCUMENT)
            .language("de_DE", GERMAN_DOCUMENT)
            .language("pl_PL", POLISH_DOCUMENT)
            .build()
            .unwrap()
    }

    fn entries(text: &Text) -> Vec<(String, String)> {
        let map = serde_json::to_value(text).unwrap();
        let map = map.as_object().unwrap().iter();
        map.map(|(language, text)| (language.clone(), text.as_str().unwrap().to_owned()))
            .collect()
    }

    fn pairs(entries: &[(&str, &str)]) -> Vec<(String, String)> {
        let entries = entries.iter();
        entries
            .map(|(language, text)| ((*language).to_owned(), (*text).to_owned()))
            .collect()
    }

    #[test]
    fn a_text_has_every_language_that_has_the_key() {
        let texts = catalog();
        assert_eq!(texts.languages(), ["de_DE", "en_US", "pl_PL"]);
        assert_eq!(
            entries(&texts.text("title")),
            pairs(&[
                ("de_DE", "Koppeln"),
                ("en", "Pairing"),
                ("en_US", "Pairing")
            ])
        );
        // A key that only English has, with quoting.
        assert_eq!(
            entries(&texts.text("pairing.quoted")),
            pairs(&[
                ("en", "It's {not} a parameter"),
                ("en_US", "It's {not} a parameter")
            ])
        );
    }

    #[test]
    fn texts_take_parameters_and_plurals() {
        let texts = catalog();
        let pin = texts.format("pairing.pin", &Args::new().with("device", "TV"));
        assert_eq!(pin.get("en"), Some("PIN shown on TV"));
        assert_eq!(pin.get("de_DE"), Some("PIN auf TV"));

        let found = |count: i32| texts.format("pairing.found", &Args::new().with("count", count));
        let forms = |language: &str| {
            let counts = [0, 1, 2, 5, 22].map(found);
            counts.map(|text| text.get(language).unwrap().to_owned())
        };
        assert_eq!(
            forms("en_US"),
            [
                "No device found",
                "1 device found",
                "2 devices found",
                "5 devices found",
                "22 devices found"
            ]
        );
        assert_eq!(
            forms("pl_PL"),
            [
                "0 urządzeń",
                "1 urządzenie",
                "2 urządzenia",
                "5 urządzeń",
                "22 urządzenia"
            ]
        );
        // Counts and numbers of other types.
        let count = Args::new().with("count", 3_usize);
        assert_eq!(
            texts.format("pairing.found", &count).get("en"),
            Some("3 devices found")
        );
    }

    #[test]
    fn a_text_that_cannot_be_made_is_its_key() {
        let texts = catalog();
        assert_eq!(
            entries(&texts.text("no.such.key")),
            pairs(&[("en", "no.such.key")])
        );
        // A value is missing: no language can make the text.
        assert_eq!(
            entries(&texts.text("pairing.pin")),
            pairs(&[("en", "pairing.pin")])
        );
        // A key that English lacks keeps the languages that have it.
        let german = Catalog::builder()
            .language("en_US", "{}")
            .language("de_DE", r#"{ "nur": "Nur deutsch" }"#)
            .build()
            .unwrap();
        assert_eq!(
            entries(&german.text("nur")),
            pairs(&[("de_DE", "Nur deutsch"), ("en", "nur")])
        );
    }

    #[test]
    fn a_catalog_that_cannot_be_used_is_refused() {
        let build = |code: &str, json: &str| {
            let built = Catalog::builder()
                .language("en_US", "{}")
                .language(code, json)
                .build();
            built.unwrap_err().to_string()
        };
        assert!(build("de_DE", "[]").contains("de_DE is not a JSON object"));
        assert!(build("de_DE", "{ nope").contains("de_DE is not a JSON object"));
        assert_eq!(
            build("de_DE", r#"{ "a": { "b": 5 } }"#),
            "the value of `a.b` in de_DE is not a text"
        );
        let plural = build("de_DE", r#"{ "a": "{n, plural, one {x}}" }"#);
        assert!(
            plural.starts_with("the text of `a` in de_DE is not valid: "),
            "{plural}"
        );
        assert!(plural.contains("MISSING_OTHER_CLAUSE"), "{plural}");
        for code in [
            "german", "DE", "de-DE", "de_de", "de_", "_DE", "d", "zz_ZZ9",
        ] {
            assert_eq!(
                build(code, "{}"),
                format!("`{code}` is not a language code")
            );
        }

        let none = Catalog::builder()
            .language("de_DE", "{}")
            .build()
            .unwrap_err();
        assert_eq!(
            none.to_string(),
            "no document for the fallback language en_US"
        );
        let german = Catalog::builder()
            .language("de_DE", r#"{ "a": "A" }"#)
            .fallback("de_DE");
        assert_eq!(german.build().unwrap().text("a").get("en"), Some("A"));
    }

    #[test]
    fn the_languages_of_the_remote_are_language_codes() {
        for code in [
            "da_DK", "de_CH", "de_DE", "en_US", "es_ES", "fi_FI", "fr_FR", "hu_HU", "it_IT",
            "nl_NL", "no_NO", "pl_PL", "pt_PT", "sk_SK", "sv_SE", "en", "de",
        ] {
            assert_eq!(locale(code).unwrap(), code.replace('_', "-"));
        }
    }

    #[test]
    fn a_catalog_is_read_from_a_directory() {
        let dir = std::env::temp_dir().join(format!("ucr-integration-i18n-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("en_US.json"), ENGLISH_DOCUMENT).unwrap();
        std::fs::write(dir.join("de_DE.json"), format!("\u{feff}{GERMAN_DOCUMENT}")).unwrap();
        std::fs::write(dir.join("notes.txt"), "not a document").unwrap();
        let texts = Catalog::from_dir(&dir).unwrap();
        assert_eq!(texts.languages(), ["de_DE", "en_US"]);

        // A new translation is a new file.
        std::fs::write(dir.join("it_IT.json"), r#"{ "title": "Abbinamento" }"#).unwrap();
        let texts = Catalog::from_dir(&dir).unwrap();
        assert_eq!(texts.text("title").get("it_IT"), Some("Abbinamento"));

        std::fs::write(dir.join("Italian.json"), "{}").unwrap();
        let error = Catalog::from_dir(&dir).unwrap_err();
        assert!(matches!(error, CatalogError::Language(_)), "{error}");
        std::fs::remove_dir_all(&dir).unwrap();
        let error = Catalog::from_dir(&dir).unwrap_err();
        assert!(matches!(error, CatalogError::Io { .. }), "{error}");
    }

    #[test]
    fn a_catalog_is_laid_over_another() {
        let base = catalog();
        let upper = Catalog::builder()
            .language("en_US", r#"{ "title": "Connect", "extra": "Extra" }"#)
            .language("fr_FR", r#"{ "title": "Connecter" }"#)
            .build()
            .unwrap();
        let texts = upper.over(&base);
        assert_eq!(texts.languages(), ["de_DE", "en_US", "fr_FR", "pl_PL"]);
        assert_eq!(
            entries(&texts.text("title")),
            pairs(&[
                ("de_DE", "Koppeln"),
                ("en", "Connect"),
                ("en_US", "Connect"),
                ("fr_FR", "Connecter")
            ])
        );
        assert_eq!(texts.text("extra").get("en"), Some("Extra"));
        let pin = texts.format("pairing.pin", &Args::new().with("device", "TV"));
        assert_eq!(pin.get("en"), Some("PIN shown on TV"));
        // The catalogs that were combined are as they were.
        assert_eq!(base.text("title").get("en"), Some("Pairing"));
    }

    #[test]
    fn the_documents_of_the_library_are_valid_and_complete() {
        let texts = Catalog::library();
        assert!(texts.languages().contains(&FALLBACK));
        let keys = |code: &str| {
            let language = &texts.shared.languages[code];
            let mut keys: Vec<_> = language.messages.keys().cloned().collect();
            keys.sort();
            keys
        };
        // No language has a key that English lacks: it would never be shown as intended.
        let english = keys(FALLBACK);
        for code in texts.languages() {
            let unknown: Vec<_> = keys(code)
                .into_iter()
                .filter(|key| !english.contains(key))
                .collect();
            assert!(
                unknown.is_empty(),
                "{code} has keys that {FALLBACK} lacks: {unknown:?}"
            );
        }
        // The languages of the Remote and the web configurator, each with every text: an
        // entry per language and the English one.
        let languages = [
            "da_DK", "de_CH", "de_DE", "en_US", "es_ES", "fi_FI", "fr_FR", "hu_HU", "it_IT",
            "nl_NL", "no_NO", "pl_PL", "pt_PT", "sk_SK", "sv_SE",
        ];
        assert_eq!(texts.languages(), languages);
        // The arguments of all texts.
        let args = Args::new()
            .with("field", "pin")
            .with("line", 2_usize)
            .with("column", 11_usize)
            .with("level", "info")
            .with("name", "TV");
        for key in &english {
            let text = serde_json::to_value(texts.format(key, &args)).unwrap();
            let entries = text.as_object().unwrap();
            assert_eq!(entries.len(), languages.len() + 1, "{key}: {text}");
            assert!(entries.values().all(|entry| entry != key), "{key}: {text}");
        }
        let unexpected = texts.text("setup.error.unexpected");
        assert_eq!(unexpected.get("en"), Some("The setup failed unexpectedly."));
        let invalid = texts.format(
            "setup.error.invalid_value",
            &Args::new().with("field", "pin"),
        );
        assert_eq!(
            invalid.get("fr_FR"),
            Some("La valeur de pin n'est pas valide.")
        );
    }

    #[test]
    fn a_catalog_can_be_shared_between_tasks() {
        fn shared<T: Send + Sync + 'static>() {}
        shared::<Catalog>();
    }
}
