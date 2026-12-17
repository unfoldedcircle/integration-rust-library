# Tasks

## 1. Rules

- [x] 1.1 `src/artwork/size.rs`: `SizeRule`, the closure implementation, the rule list with the driver's rules first, the built-in rules (Plex, Jellyfin and Emby, Google, YouTube), the query editing; table tests per rule
- [x] 1.2 `src/artwork/mod.rs`: `ArtworkConfig::size_rule` and `builtin_size_rules`, the rules in the settings and the store, re-export `SizeRule` and `Url`

## 2. Loading

- [x] 2.1 `src/artwork/download.rs` and `src/artwork/mod.rs`: load a URL through the rules, fall back to the original, headers and certificates only on the same origin, debug logs; tests with the test server: rewritten path requested, fallback after 404, no fallback after a timeout, name unchanged, headers dropped for another origin, driver rule first, built-in rules off

## 3. Docs and gates

- [x] 3.1 The artwork chapter of the book, rustdoc of `ArtworkConfig` and `SizeRule`, CHANGELOG, gates

## Workflow follow-up

- Archive the change after its pull request has merged to `main`, after `media-artwork`, which
  adds the capability `artwork-images`.
