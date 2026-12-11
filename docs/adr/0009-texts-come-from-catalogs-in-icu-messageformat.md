# ADR 0009 — Texts for the user come from catalogs of ICU MessageFormat, never from code

|                |                                      |
| -------------- | ------------------------------------ |
| **Status**     | Accepted                             |
| **Supersedes** | — (none)                             |
| **Date**       | 2026-12-11                           |
| **Deciders**   | integration-rust-library maintainers |
| **Related**    | change `translation-catalogs`        |

## Context

The Remote and the web configurator support 15 languages, translated with the SimpleLocalize
service. A text for the user is sent to a Remote as a map from language to text. The first
standard setup flow of the library had its texts in code, in three languages; the maintainers
ruled that out: a standard flow has to exist in every supported language, and a language has
to be added without touching code.

SimpleLocalize exchanges, among others, one JSON document per language. For that format it
leaves parameters and plurals to the library that reads the document, as ICU MessageFormat in
the value. The web configurator uses exactly this, with `intl-messageformat` of the FormatJS
project. SimpleLocalize has no format for Mozilla Fluent, the usual choice in Rust.

## Decision

**A text the library shows to a user comes from a catalog, never from a literal in code.**
The library has its own catalog in `crates/ucr-integration/locales/`, one JSON document per
language, named by the language code of the Remote (`en_US`, `de_DE`). Every document of the
directory is part of the library: a language is added with a file.

**A value is ICU MessageFormat.** Parameters are `{name}`, a plural is one key with the
forms of the language. The format is the one of the web configurator, so both can share
translators, tooling and review rules.

**Messages are formatted by `formatjs_icu_messageformat`**, the Rust runtime of the FormatJS
project, on ICU4X for the plural rules. The library writes no parser and no formatter.

**The same catalogs are public API** (`ucr_integration::i18n`), so a driver takes its own
texts from documents of the same form.

**English (`en_US`) is the source and the fallback.** Other languages come from the
translation service and may lack keys; a Remote then falls back by its own rules.

## Consequences

- The minimum supported Rust version follows the formatter (1.92 when this was decided).
- A release binary grows by about 3 MB of ICU4X data and code.
- Texts cannot be checked by the compiler: a missing key shows as its key and a warning. The
  documents are checked when they are read, and the library's own in a unit test.
- Error texts of command responses are not covered by this decision; they are for
  developers and logs first, and issue #21 questions them.

## Alternatives considered

- **Fluent** (`fluent-templates`): mature in Rust, but SimpleLocalize cannot exchange it.
- **`rust-i18n`**: JSON documents, but no plurals.
- **gettext**: supported by SimpleLocalize with plurals, but the Rust crate is unmaintained
  and needs compiled catalogs.
- **Own formatter on `icu_plurals`**: rejected in favour of an existing parser and runtime.
