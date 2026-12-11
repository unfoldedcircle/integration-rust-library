# translations Specification

## Purpose

Lets a driver, and the library itself, take the texts for the user of a Remote from catalogs
of translations, so that a text exists in every supported language without code per
language.

## Requirements

### Requirement: A catalog gives a text in every language that has it
A catalog SHALL hold, per language, texts by key, read from one JSON document per language
whose name is the code of the language (`en_US`, `de_DE`) and whose objects may be nested;
a nested key is addressed with dots. For a key the catalog SHALL give a text with an entry
for each language that has the key, under the code of its document, and with the text of
the fallback language under `en`. A language that lacks the key SHALL have no entry.

#### Scenario: Three languages, one without the key
- **WHEN** `en_US` and `de_DE` have the key `setup.title` and `fr_FR` does not
- **THEN** the text has the entries `en_US`, `de_DE` and `en`, and none for `fr_FR`

#### Scenario: A key that no language has
- **WHEN** a text is asked for a key that the fallback language does not have
- **THEN** the text is the key itself, and a warning is logged

### Requirement: Texts take parameters and plurals
A text of a catalog SHALL be ICU MessageFormat. Formatting a key with arguments SHALL fill
`{name}` parameters and choose the plural form by the rules of each language.

#### Scenario: A plural in English and Polish
- **WHEN** the key has `{count, plural, one {# device} few {# urządzenia} many {# urządzeń} other {# devices}}` and is formatted with count 5
- **THEN** the English entry uses the form `other` and the Polish entry the form `many`

#### Scenario: A missing argument
- **WHEN** a key is formatted without an argument its text needs
- **THEN** the languages that need it have no entry, a warning is logged, and if no entry is left the text is the key

### Requirement: A language is added with a file
A catalog SHALL be readable from all JSON documents of a directory at run time, and from
documents given in code. Adding a document SHALL add its language, with no other change.
The catalog of the library SHALL contain every document of its `locales` directory.

#### Scenario: A new translation
- **WHEN** `it_IT.json` is added to the directory a driver reads its catalog from
- **THEN** texts of the catalog have an entry `it_IT`

### Requirement: A catalog that cannot be used is refused when it is read
Reading a catalog SHALL fail with an error that names the document, and the key where
there is one, if a document is not JSON, a value is not text or an object, a text is not
valid ICU MessageFormat, the name of a document is not a language code, or the fallback
language is missing.

#### Scenario: A plural without the form other
- **WHEN** a text has a plural without `other`
- **THEN** reading the catalog fails and names the language and the key

### Requirement: Catalogs can be combined
A driver SHALL be able to lay one catalog over another: the result has the languages and
keys of both, with the texts of the upper one where both have a key.

#### Scenario: A driver changes a text of the library
- **WHEN** a driver lays a catalog with the key `setup.error.unexpected` over the catalog of the library
- **THEN** that key has the driver's text and every other key the library's
