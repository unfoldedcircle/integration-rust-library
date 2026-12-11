# Design

## Context

Current State Analysis, measured at commit `d50f4c4` (`feat/log-level-field`), paths relative
to `crates/ucr-integration/`:

- Every entity type of the Integration API has a kind in `src/entity/` but `webview`; the
  README says so. `uc_api` v0.23.0 has the type and its option names
  (`uc_api::EntityType::Webview`, `WebviewOptionField`).
- A kind can check a definition when the entity is added or redefined
  (`EntityKind::validate`, `src/entity/mod.rs:91`); the remote kind does
  (`src/entity/remote.rs`).
- A Remote that tells its supported entity types is only told of entities of those types
  (`Session::supports`, `src/engine/core.rs`).
- The message trace replaces the values of the keys `token`, `password` and four more
  (`src/protocol/trace.rs:10`). `header_value` and the `value` of a cookie are not among
  them.
- The web view entity documentation of the Integration API: no features, no commands for a
  driver, the state `ON` and the common states, and the options this change types.

## Goals / Non-Goals

**Goals:** a web view without JSON; a mistake a Remote would silently ignore is an error in
the driver; no secret of a web view in a log.

**Non-Goals:** the user overrides and the global web view settings, which are the Remote's;
checks that need what only the Remote knows (its model for the buttons, public suffixes for
cookie domains, whether `expires` is a date).

## Decisions

### Public API (`ucr_integration::entity`, additive)

```rust
Webview::entity(id, name, url) -> Entity<Webview>
impl Entity<Webview> {
    with_auth(WebviewAuth)                     // ::basic(user, password) ::bearer(token) ::header(name, value)
    with_certificate(sha256)                   // accept this invalid certificate
    allowing_invalid_certificates()            // accept any, only without a fingerprint
    with_cookie(WebviewCookie)                 // ::new(name, value) .domain .path .secure .http_only .expires
    with_zoom(percent)  with_background_color("#RRGGBB")  with_user_agent(WebviewUserAgent)
    with_navigation()  with_reload_interval(seconds)  with_device_api()
    with_button(PhysicalButton, WebviewButtonAction)   // Pass, Function(WebviewFunction), Key(WebviewKey)
}
WebviewState { On, Unavailable, Unknown }   WebviewUpdate   // state only
```

- The page is an argument of `Webview::entity`, because it is the one required option.
- `PhysicalButton` is the type of the remote kind (`entity::ui`).
- `Command = Infallible`, so the handler is `NoCommands`, as for a sensor.
- `Debug` of `WebviewAuth` and `WebviewCookie` does not show the secret.
- The option types serialize to the JSON of the API; the definition holds that JSON, as for
  the other kinds.

### Checks

The rules of the entity documentation that need no knowledge of the Remote, listed in the
spec. They run in `EntityKind::validate` on the JSON of the options, so a definition changed
by other means is checked too. The first problem is reported with the path of the option
(`options.auth.header_name`).

The URL is checked by hand (scheme, a host, no user name, length): a URL crate would be a
new dependency for four rules.

### Tracing

`header_value` joins the secret keys. Under the key `cookies`, the `value` of each item is
replaced. `value` alone is no secret key: other messages use it for harmless values.

## Failure-Mode Analysis

| Failure | Behaviour |
|---|---|
| An option a Remote would refuse | `Error::InvalidEntity` at `add_entity` or `redefine`; nothing changes. |
| An option only a Remote can check is wrong | The Remote ignores the entity, as documented; out of reach for the driver. |
| A Remote that does not know web views | It is not told of the entity (existing behaviour for unknown types), if it told its types. |
| Message tracing is on | The traced definition has `***` for the secrets. |

## Risks / Trade-offs

- [The checks can drift from the Remote's] → They are the documented rules, and only refuse;
  a rule that is too strict is a bug to fix here.
- [Secrets are in the memory of the driver and in the definition it sends] → That is how a
  Remote gets them. They are kept out of logs and `Debug` output.

## Migration Plan

Additive. A driver that defines a web view with `Raw` keeps working.

## Open Questions

None.
