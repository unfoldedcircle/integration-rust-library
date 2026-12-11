//! Message tracing without secrets.

use serde_json::Value;

/// The log target of traced messages.
pub(crate) const TARGET: &str = "ucr_integration::msg";

const REDACTED: &str = "***";
/// Keys whose value is a secret.
const SECRET_KEYS: [&str; 6] = [
    "token",
    "access_token",
    "refresh_token",
    "password",
    "pin",
    "client_secret",
];
/// Keys whose value is what the user entered during setup: all of it is treated as secret.
const SETUP_KEYS: [&str; 2] = ["setup_data", "input_values"];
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
}
