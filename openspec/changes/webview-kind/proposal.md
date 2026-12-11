# Proposal

## Why

The web view entity is the one entity type of the Integration API without a typed kind: a
driver builds its options as JSON. The options are many (the page, credentials, a
certificate exception, cookies, the display, buttons), and a Remote ignores a web view
with an invalid option without telling the driver. The options also hold secrets, which the
message trace of the library would log, because it does not know them.

## What Changes

- Entity kind `Webview` with typed options: `WebviewAuth`, `WebviewCookie`,
  `WebviewUserAgent`, `WebviewButtonAction`, `WebviewFunction`, `WebviewKey`; and
  `WebviewState`, `WebviewUpdate`. A web view has no commands for the driver.
- The library checks the options when the entity is added or redefined and reports the
  first problem as `Error::InvalidEntity`.
- The message trace replaces the header value of the credentials and the values of cookies
  (the token and the password are replaced already).

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `entity-kinds`: the web view kind.
- `message-tracing`: the secrets of a web view are not traced.

## Impact

- Integration API: `available_entities` and `entity_available` with the entity type
  `webview`, for Remotes that list it in their supported entity types (firmware 2.14.0 and
  newer). Other Remotes are not told of the entity, as for any type they do not know.
- No new crates. Additive.
