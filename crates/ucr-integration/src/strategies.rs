//! Values for property tests.

use proptest::prelude::*;
use serde_json::{Map, Value};

/// Any JSON value, nested a few levels deep.
pub(crate) fn json() -> impl Strategy<Value = Value> + Clone {
    let leaf = prop_oneof![
        Just(Value::Null),
        any::<bool>().prop_map(Value::from),
        any::<i64>().prop_map(Value::from),
        any::<f64>().prop_map(Value::from),
        ".{0,300}".prop_map(Value::from),
    ];
    leaf.prop_recursive(4, 64, 8, |inner| {
        prop_oneof![
            prop::collection::vec(inner.clone(), 0..8).prop_map(Value::Array),
            prop::collection::vec((key(), inner), 0..8)
                .prop_map(|entries| Value::Object(entries.into_iter().collect::<Map<_, _>>())),
        ]
    })
}

/// A key of a JSON object: mostly ones the Integration API uses, sometimes any.
pub(crate) fn key() -> impl Strategy<Value = String> {
    prop_oneof![
        3 => prop::sample::select(KEYS.as_slice()).prop_map(str::to_owned),
        1 => "[a-z_]{1,12}",
    ]
}

const KEYS: [&str; 26] = [
    "token",
    "access_token",
    "refresh_token",
    "password",
    "pin",
    "client_secret",
    "header_value",
    "cookies",
    "value",
    "setup_data",
    "input_values",
    "settings",
    "field",
    "text",
    "textarea",
    "entity_id",
    "entity_type",
    "entity_ids",
    "cmd_id",
    "params",
    "confirm",
    "reconfigure",
    "paging",
    "limit",
    "page",
    "media_id",
];
