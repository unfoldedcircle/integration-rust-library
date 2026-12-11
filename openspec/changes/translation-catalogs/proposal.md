# Proposal

## Why

A text for the user of a Remote is a map from language to text, and a driver writes each
language in its code. The Remote and the web configurator support 15 languages, translated
with the SimpleLocalize service; a driver developer expects the same of the pages the
library itself shows, and of a driver's own pages without one line of code per language. The
maintainers ruled out language texts in code.

The library itself sends a few texts to the user today, in English only: the messages for a
missing or invalid value of a setup page, and for a setup flow that failed unexpectedly.

## What Changes

- New module `ucr_integration::i18n`: a `Catalog` holds the texts of all languages, read
  from one JSON file per language (`en_US.json`, `de_DE.json`), the format the web
  configurator uses with SimpleLocalize. A value is ICU MessageFormat: `{name}` parameters
  and plurals with the rules of each language. `Catalog::text` gives a `Text` with every
  language that has the key; `Catalog::format` does the same with `Args`.
- A catalog is read from a directory at run time, or from files embedded in the driver. A
  new language is a new file.
- The library has a catalog of its own in `crates/ucr-integration/locales/`, embedded by a
  build script that takes every file of the directory. Its first texts are the three
  messages above, which no longer exist in code.
- The messages are formatted by `formatjs_icu_messageformat`, the Rust runtime of the
  FormatJS project, whose `intl-messageformat` the web configurator uses.
- The minimum supported Rust version goes from 1.88 to 1.92, which the new dependency
  needs, and the toolchain of CI from 1.89 to 1.93.

Not in this change: the texts of command error responses, which issue #21 questions as a
whole; the synchronisation with SimpleLocalize (a configuration file and an account of the
maintainers); translations other than English, German and French, which come from there.

## Capabilities

### New Capabilities

- `translations`: texts for the user from catalogs of translations.

### Modified Capabilities

- `driver-setup`: the messages the library adds to a setup come in the languages of its
  catalog.

## Impact

- New dependency `formatjs_icu_messageformat` 0.3 (BSD-3-Clause) with
  `formatjs_icu_messageformat_parser` (MIT) and the ICU4X crates (Unicode-3.0), of which
  several are in the dependency tree already through `uc_api`. About 3 MB more in a release
  binary, measured with a small program.
- **Breaking for whoever builds with Rust older than 1.92.**
- A build script in `ucr-integration`. No change to the Integration API messages.
