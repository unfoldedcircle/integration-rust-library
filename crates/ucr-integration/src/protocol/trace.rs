//! Message tracing without secrets.

use serde_json::Value;

/// The log target of traced messages.
pub(crate) const TARGET: &str = "ucr_integration::msg";

const REDACTED: &str = "***";
/// Keys whose value is a secret.
const SECRET_KEYS: [&str; 7] = [
    "token",
    "access_token",
    "refresh_token",
    "password",
    "pin",
    "client_secret",
    "header_value",
];
/// The key of a list of cookies, whose values are secrets.
const COOKIES_KEY: &str = "cookies";
const COOKIE_VALUE_KEY: &str = "value";
/// Keys whose value is what the user entered during setup: all of it is treated as secret.
const SETUP_KEYS: [&str; 2] = ["setup_data", "input_values"];
/// The fields of a setup page.
const SETTINGS_KEY: &str = "settings";
/// The kinds of fields of a setup page whose value is free text, which may be a secret.
const TEXT_FIELDS: [&str; 3] = ["text", "textarea", "password"];
/// Longer strings, such as images, are replaced by their length.
const MAX_STRING: usize = 256;

/// The text of a message as it may be logged.
pub(crate) fn redacted(text: &str) -> String {
    match serde_json::from_str::<Value>(text) {
        Ok(mut value) => {
            redact(&mut value);
            value.to_string()
        }
        Err(_) => format!("<{} bytes, not JSON>", text.len()),
    }
}

fn redact(value: &mut Value) {
    match value {
        Value::Object(map) => {
            for (key, value) in map.iter_mut() {
                if SECRET_KEYS.contains(&key.as_str()) {
                    *value = REDACTED.into();
                } else if SETUP_KEYS.contains(&key.as_str()) {
                    match value {
                        Value::Object(fields) => {
                            fields.values_mut().for_each(|v| *v = REDACTED.into());
                        }
                        other => *other = REDACTED.into(),
                    }
                } else if key == SETTINGS_KEY {
                    let settings = value.as_array_mut().into_iter().flatten();
                    for field in settings.filter_map(|s| s.get_mut("field")) {
                        for kind in TEXT_FIELDS {
                            if let Some(value) =
                                field.get_mut(kind).and_then(|f| f.get_mut("value"))
                            {
                                *value = REDACTED.into();
                            }
                        }
                    }
                    redact(value);
                } else if key == COOKIES_KEY {
                    let cookies = value.as_array_mut().into_iter().flatten();
                    for cookie in cookies.filter_map(Value::as_object_mut) {
                        if let Some(value) = cookie.get_mut(COOKIE_VALUE_KEY) {
                            *value = REDACTED.into();
                        }
                    }
                    redact(value);
                } else {
                    redact(value);
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(redact),
        Value::String(text) => {
            let chars = text.chars().count();
            if chars > MAX_STRING {
                *text = format!("<{chars} characters>");
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn redacted_value(value: Value) -> Value {
        serde_json::from_str(&redacted(&value.to_string())).unwrap()
    }

    #[test]
    fn secret_keys_are_replaced() {
        let message = json!({
            "kind": "req", "id": 1, "msg": "auth",
            "msg_data": { "token": "s3cret" }
        });
        assert_eq!(
            redacted_value(message),
            json!({ "kind": "req", "id": 1, "msg": "auth", "msg_data": { "token": "***" } })
        );

        for key in SECRET_KEYS {
            let text = redacted(&json!({ "a": [{ key: { "nested": "s3cret" } }] }).to_string());
            assert!(!text.contains("s3cret"), "{key}: {text}");
        }
    }

    #[test]
    fn text_values_of_a_setup_page_are_replaced() {
        let page = json!({ "input": { "title": { "en": "Backup" }, "settings": [
            { "id": "backup", "label": { "en": "Backup" }, "field": { "textarea": { "value": "{\"token\":1}" } } },
            { "id": "host", "label": { "en": "Host" }, "field": { "text": { "value": "10.0.0.2", "regex": "^.+$" } } },
            { "id": "key", "label": { "en": "Key" }, "field": { "password": { "value": "abc" } } },
            { "id": "port", "label": { "en": "Port" }, "field": { "number": { "value": 8080 } } },
            { "id": "note", "label": { "en": "Note" }, "field": { "label": { "value": { "en": "Read this" } } } }
        ] } });
        let redacted = redacted_value(json!({ "msg_data": { "require_user_action": page } }));
        let settings = &redacted["msg_data"]["require_user_action"]["input"]["settings"];
        assert_eq!(
            settings[0]["field"],
            json!({ "textarea": { "value": "***" } })
        );
        assert_eq!(
            settings[1]["field"],
            json!({ "text": { "value": "***", "regex": "^.+$" } })
        );
        // `password` is a secret key: the whole field is hidden.
        assert_eq!(settings[2]["field"], json!({ "password": "***" }));
        assert_eq!(settings[3]["field"], json!({ "number": { "value": 8080 } }));
        assert_eq!(
            settings[4]["field"],
            json!({ "label": { "value": { "en": "Read this" } } })
        );
        assert_eq!(settings[1]["label"], json!({ "en": "Host" }));
    }

    #[test]
    fn setup_values_are_replaced() {
        let message = json!({
            "msg": "set_driver_user_data",
            "msg_data": { "input_values": { "api_key": "abc", "host": "10.0.0.2" } }
        });
        assert_eq!(
            redacted_value(message),
            json!({
                "msg": "set_driver_user_data",
                "msg_data": { "input_values": { "api_key": "***", "host": "***" } }
            })
        );
        assert_eq!(
            redacted_value(json!({ "setup_data": { "pwd": "abc" }, "reconfigure": true })),
            json!({ "setup_data": { "pwd": "***" }, "reconfigure": true })
        );
        assert_eq!(
            redacted_value(json!({ "setup_data": "abc" })),
            json!({ "setup_data": "***" })
        );
    }

    #[test]
    fn long_strings_are_shortened() {
        let image = "A".repeat(MAX_STRING + 1);
        assert_eq!(
            redacted_value(json!({ "image": image, "title": "A".repeat(MAX_STRING) })),
            json!({ "image": "<257 characters>", "title": "A".repeat(MAX_STRING) })
        );
    }

    #[test]
    fn other_values_are_kept() {
        let message = json!({ "kind": "event", "msg": "device_state", "msg_data": { "state": "CONNECTED" }, "n": [1, true, null] });
        assert_eq!(redacted_value(message.clone()), message);
    }

    #[test]
    fn text_that_is_not_json_is_not_logged() {
        assert_eq!(redacted("token=s3cret"), "<12 bytes, not JSON>");
    }

    #[test]
    fn the_secrets_of_a_web_view_are_replaced() {
        let entity = |auth: Value| {
            json!({ "msg": "entity_available", "msg_data": {
                "entity_type": "webview",
                "options": {
                    "url": "https://hub.local/energy",
                    "auth": auth,
                    "cookies": [
                        { "name": "session", "value": "s3cret-cookie", "path": "/" },
                        { "name": "layout", "value": "s3cret-layout" }
                    ]
                }
            }})
        };
        for auth in [
            json!({ "type": "basic", "username": "admin", "password": "s3cret-password" }),
            json!({ "type": "bearer", "token": "s3cret-token" }),
            json!({ "type": "header", "header_name": "X-API-Key", "header_value": "s3cret-key" }),
        ] {
            let traced = redacted_value(entity(auth));
            assert!(!traced.to_string().contains("s3cret"), "{traced}");
            let options = &traced["msg_data"]["options"];
            assert_eq!(options["url"], "https://hub.local/energy");
            assert_eq!(
                options["cookies"],
                json!([
                    { "name": "session", "value": "***", "path": "/" },
                    { "name": "layout", "value": "***" }
                ])
            );
        }
        // A value elsewhere is no secret.
        let dropdown = json!({ "field": { "dropdown": { "value": "info" } } });
        assert_eq!(redacted_value(dropdown.clone()), dropdown);
    }

    #[test]
    fn secrets_next_to_cookies_are_replaced_too() {
        let message = json!({ "cookies": { "token": "s3cret", "list": [{ "pin": "1234" }] } });
        assert_eq!(
            redacted_value(message),
            json!({ "cookies": { "token": "***", "list": [{ "pin": "***" }] } })
        );
    }

    mod properties {
        use proptest::prelude::*;
        use serde_json::{Value, json};

        use super::super::redacted;
        use crate::strategies::json;

        const SECRET: &str = "pr0p-s3cret";
        // The secrets as the API and the setup define them, written out here so that a key
        // the redaction misses is not missed by the test as well.
        /// Keys whose value is a secret.
        const SECRETS: [&str; 7] = [
            "token",
            "access_token",
            "refresh_token",
            "password",
            "pin",
            "client_secret",
            "header_value",
        ];
        /// Keys of what the user entered during setup.
        const SETUP: [&str; 2] = ["setup_data", "input_values"];
        /// Fields of a setup page with free text.
        const TEXTS: [&str; 3] = ["text", "textarea", "password"];

        /// Every place a Remote or a driver puts a secret.
        fn with_secret() -> impl Strategy<Value = Value> {
            let mut places = Vec::new();
            for key in SECRETS {
                places.push(json!({ key: SECRET }));
                places.push(json!({ key: { "nested": [SECRET] } }));
            }
            for key in SETUP {
                places.push(json!({ key: SECRET }));
                places.push(json!({ key: { "address": SECRET } }));
            }
            for kind in TEXTS {
                places.push(
                    json!({ "settings": [{ "id": "a", "field": { kind: { "value": SECRET } } }] }),
                );
            }
            places.push(json!({ "cookies": [{ "name": "session", "value": SECRET }] }));
            prop::sample::select(places)
        }

        /// Puts `secret` into every object of `value`, at any depth.
        fn insert(value: &mut Value, secret: &Value) {
            match value {
                Value::Object(map) => {
                    map.values_mut().for_each(|child| insert(child, secret));
                    map.insert("carrier".to_owned(), secret.clone());
                }
                Value::Array(items) => items.iter_mut().for_each(|child| insert(child, secret)),
                _ => {}
            }
        }

        /// Whether every value of `value` that is a secret is hidden: the rules of the
        /// redaction, as a check of its output.
        fn hidden(value: &Value) -> bool {
            match value {
                Value::Object(map) => map.iter().all(|(key, value)| {
                    let key = key.as_str();
                    if SECRETS.contains(&key) {
                        value == "***"
                    } else if SETUP.contains(&key) {
                        match value {
                            Value::Object(fields) => fields.values().all(|v| v == "***"),
                            other => other == "***",
                        }
                    } else if key == "settings" {
                        let settings = value.as_array().into_iter().flatten();
                        let fields = settings.filter_map(|setting| setting.get("field"));
                        let mut texts = fields.flat_map(|field| {
                            TEXTS
                                .iter()
                                .filter_map(|kind| field.get(kind)?.get("value"))
                        });
                        texts.all(|text| text == "***") && hidden(value)
                    } else if key == "cookies" {
                        let cookies = value.as_array().into_iter().flatten();
                        let mut values = cookies.filter_map(|cookie| cookie.get("value"));
                        values.all(|v| v == "***") && hidden(value)
                    } else {
                        hidden(value)
                    }
                }),
                Value::Array(items) => items.iter().all(hidden),
                _ => true,
            }
        }

        /// The text of a JSON value, valid, cut, or with one character changed.
        fn text() -> impl Strategy<Value = String> {
            (json(), 0..3_u8, any::<prop::sample::Index>(), any::<char>()).prop_map(
                |(value, change, at, c)| {
                    let mut text = value.to_string();
                    let chars: Vec<(usize, char)> = text.char_indices().collect();
                    let (index, old) = chars[at.index(chars.len())];
                    match change {
                        0 => {}
                        1 => text.truncate(index),
                        _ => text.replace_range(index..index + old.len_utf8(), &c.to_string()),
                    }
                    text
                },
            )
        }

        proptest! {
            #[test]
            fn no_secret_is_logged(mut value in json(), secret in with_secret()) {
                insert(&mut value, &secret);
                let value = json!({ "msg_data": { "other": value, "carrier": secret } });
                let logged = redacted(&value.to_string());
                prop_assert!(!logged.contains(SECRET), "{}", logged);
            }

            #[test]
            fn every_value_under_a_secret_key_is_hidden(value in json()) {
                let logged = redacted(&value.to_string());
                let logged: Value = serde_json::from_str(&logged).unwrap();
                prop_assert!(hidden(&logged), "{}", logged);
            }

            #[test]
            fn any_text_is_logged_as_json_or_not_at_all(text in text()) {
                let logged = redacted(&text);
                if serde_json::from_str::<Value>(&text).is_ok() {
                    prop_assert!(serde_json::from_str::<Value>(&logged).is_ok(), "{}", logged);
                } else {
                    prop_assert_eq!(logged, format!("<{} bytes, not JSON>", text.len()));
                }
            }
        }
    }
}
