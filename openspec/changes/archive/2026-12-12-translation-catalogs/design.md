# Design

## Context

Current State Analysis, measured at commit `7021a33` (`feat/media-position`), paths relative
to `crates/ucr-integration/`:

- `Text` (`src/text.rs:26`) is a map from language code to text; a driver fills it with
  `Text::en(..).with("de", ..)`.
- The library sends three texts to a user, in English only: "missing value: {id}" and
  "invalid value: {id}" (`src/setup/values.rs:36`, `:56`) and "the setup flow failed
  unexpectedly" (`src/setup/mod.rs:297`).
- `rust-version` is 1.88 (`Cargo.toml:8`); CI builds with 1.89 and checks 1.88
  (`.github/workflows/ci.yml:19`, `:21`).
- The crate has no build script.

Facts about the surroundings, checked for this change:

- The web configurator keeps `src/i18next/<language>.json` with nested keys and ICU
  MessageFormat values, synchronised with SimpleLocalize as `single-language-json`.
- The user interface of the Remote picks a text from a map in this order: the exact code
  (`de_CH`), the language (`de`), the default country (`de_DE`), another variant of the
  language (never `de_CH` for another German), then English.
- `formatjs_icu_messageformat` 0.3.4 needs Rust 1.92. Tried with a small program: Polish
  plurals are right (2 few, 5 many, 22 few), `=0`, `#` and quoting work, a plural without
  `other` is a parse error, and a locale has to be written `de-DE`, not `de_DE`.

## Goals / Non-Goals

**Goals:** no user text in library code; one file per language, the format the translation
service exchanges; the same for the texts of a driver; a mistake in a document is found when
it is read.

**Non-Goals:** number, date and unit formatting beyond what a message asks for; choosing one
language in the driver (a Remote chooses); the configuration of the synchronisation with
SimpleLocalize; texts of command error responses.

## Decisions

### Public API (`ucr_integration::i18n`, additive)

```rust
pub struct Catalog;                       // cheap to clone
impl Catalog {
    pub fn builder() -> CatalogBuilder;
    pub fn from_dir(path) -> Result<Catalog, CatalogError>;    // every *.json of the directory
    pub fn library() -> Catalog;                               // the texts of the library itself
    pub fn text(&self, key: &str) -> Text;
    pub fn format(&self, key: &str, args: &Args) -> Text;
    pub fn over(&self, base: &Catalog) -> Catalog;             // this one where both have a key
    pub fn languages(&self) -> Vec<&str>;
}
pub struct CatalogBuilder;                // .language("en_US", json) .dir(path) .fallback("en_US") .build()
pub struct Args;                          // Args::new().with("count", 2).with("name", "Hub")
#[non_exhaustive] pub enum CatalogError { Io, Json, Value, Message, Language, NoFallback }
```

```rust
// A driver, with documents embedded in its binary or next to it:
let texts = Catalog::builder()
    .language("en_US", include_str!("../locales/en_US.json"))
    .language("de_DE", include_str!("../locales/de_DE.json"))
    .build()?;
let texts = Catalog::from_dir("locales")?;
ctx.ask(Form::new(texts.text("pairing.title")).field(Field::text("pin", texts.text("pairing.pin")))).await?;
```

### What a text contains

For each language of the catalog that has the key, an entry under the name of its document
(`de_DE`, `de_CH`, `en_US`), which is the exact code a Remote looks for first. In addition
the text of the fallback language under `en`, the entry every Remote ends at. A language
without the key gets no entry and the Remote falls back by its own rules.

Alternative: also an entry per bare language (`de`). Rejected: the Remote already goes from
`de_AT` to `de_DE`, and it would nearly double each text.

### Reading and checking

A document is parsed and flattened to dotted keys; each value is compiled once as a message.
The name of a document must be a language code (`xx` or `xx_YY`); it is given to the
formatter as `xx-YY`. Errors name the document and the key. The fallback language (`en_US`
unless set) must be among the documents.

A text that is asked for and cannot be made is not an error at the call: the key is shown
and a warning is logged, as translation libraries do. A flow in front of a user must not
fail for a missing translation.

### The catalog of the library

`build.rs` lists `locales/*.json` and writes a table of `include_str!` calls to `OUT_DIR`,
so a new document needs no change in code. `Catalog::library()` compiles it once; a unit
test reads it, so a broken document fails the tests and not a driver in the field. The
first keys are `setup.error.missing_value`, `setup.error.invalid_value` (both with
`{field}`) and `setup.error.unexpected`.

Alternative: a crate that embeds a directory (`include_dir`). Rejected: a new dependency for
twenty lines of build script.

For a driver, embedding its documents without listing them needs its own build script or
such a crate; `from_dir` needs neither. The module documentation shows both.

### Not optional

The catalogs are part of every build, not a feature: the setup code of the library depends
on them, and two ways to produce its texts would be one too many.

### Rust version

`rust-version` 1.92, the toolchain of CI 1.93 (one above the minimum, as before).

## Failure-Mode Analysis

| Failure | Behaviour |
|---|---|
| A document is not JSON, a value is a number, a message is malformed | `CatalogError` when the catalog is read, with the language and the key. |
| The key is missing in the fallback language | The text is the key; a warning names the key. |
| The key is missing in another language | No entry for that language. |
| An argument is missing | No entry for the languages whose message needs it; a warning; the key if none is left. |
| The directory of `from_dir` is missing or empty | `CatalogError::Io`, or `NoFallback`. |
| A document of the library is broken | The unit test that reads the library catalog fails. `Catalog::library()` would panic, which the test prevents from being released. |

## Risks / Trade-offs

- [The formatter is young (0.3)] → It is the FormatJS project's own port and is used behind
  a small module; replacing it does not change the public API.
- [Binary size and build time grow] → Accepted by the maintainers with the dependency.
- [Keys are text, not checked by the compiler] → Documents are checked when read; missing
  keys are visible and logged.

## Migration Plan

Drivers must build with Rust 1.92 or newer. `Text` keeps working as it is; catalogs are
additional.

## Open Questions

- The synchronisation with SimpleLocalize (as in the web configurator: upload `en_US.json`,
  download the others) needs the maintainers' project and is not part of this change.
