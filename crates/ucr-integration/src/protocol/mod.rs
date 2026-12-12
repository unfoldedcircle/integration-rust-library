//! The Integration API messages as the library reads and writes them. No I/O.

pub(crate) mod entity;
pub(crate) mod outgoing;
pub(crate) mod trace;
pub(crate) mod voice;

use serde::Deserialize;
use serde_json::Value;

/// A well-formed message of a Remote.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Incoming {
    Request {
        id: u32,
        msg: String,
        data: Option<Value>,
    },
    Response {
        req_id: u32,
        msg: String,
        code: u16,
        data: Option<Value>,
    },
    Event {
        msg: String,
        data: Option<Value>,
    },
}

/// Why a text message is not a well-formed message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ParseError {
    /// The `id` of the message, if it could be read.
    pub(crate) id: Option<u32>,
    pub(crate) reason: &'static str,
}

/// The fields of a message the library reads. Other fields, such as `cat` and `ts`, are
/// ignored: a newer Remote may send values this version does not know. `uc_api`'s `WsMessage`
/// would refuse the whole message for a `ts` that is not a date and time.
#[derive(Deserialize)]
struct Received {
    kind: Option<String>,
    id: Option<u32>,
    req_id: Option<u32>,
    msg: Option<String>,
    code: Option<u16>,
    msg_data: Option<Value>,
}

/// Reads a text message.
pub(crate) fn parse(text: &str) -> Result<Incoming, ParseError> {
    let message: Received = serde_json::from_str(text).map_err(|_| ParseError {
        id: id_of(text),
        reason: "not a valid JSON message",
    })?;
    let id = message.id;
    let error = |reason| ParseError { id, reason };
    let name = |msg: Option<String>| {
        msg.filter(|msg| !msg.is_empty())
            .ok_or(error("missing field: msg"))
    };

    match message.kind.as_deref() {
        Some("req") => Ok(Incoming::Request {
            id: id.ok_or(error("missing field: id"))?,
            msg: name(message.msg)?,
            data: message.msg_data,
        }),
        Some("resp") => Ok(Incoming::Response {
            req_id: message.req_id.ok_or(error("missing field: req_id"))?,
            msg: name(message.msg)?,
            code: message.code.ok_or(error("missing field: code"))?,
            data: message.msg_data,
        }),
        Some("event") => Ok(Incoming::Event {
            msg: name(message.msg)?,
            data: message.msg_data,
        }),
        Some(_) => Err(error("invalid field: kind")),
        None => Err(error("missing field: kind")),
    }
}

/// The `id` of a message that is JSON but not a valid message.
fn id_of(text: &str) -> Option<u32> {
    let value: Value = serde_json::from_str(text).ok()?;
    u32::try_from(value.get("id")?.as_u64()?).ok()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn error(text: &str) -> ParseError {
        parse(text).expect_err("the message is malformed")
    }

    #[test]
    fn a_request() {
        let text = r#"{"kind":"req","id":7,"msg":"auth","msg_data":{"token":"t"}}"#;
        assert_eq!(
            parse(text).unwrap(),
            Incoming::Request {
                id: 7,
                msg: "auth".into(),
                data: Some(json!({ "token": "t" })),
            }
        );
    }

    #[test]
    fn a_response() {
        let text =
            r#"{"kind":"resp","req_id":3,"msg":"version","code":200,"msg_data":{"api":"0.20.0"}}"#;
        assert_eq!(
            parse(text).unwrap(),
            Incoming::Response {
                req_id: 3,
                msg: "version".into(),
                code: 200,
                data: Some(json!({ "api": "0.20.0" })),
            }
        );
    }

    #[test]
    fn fields_a_newer_remote_may_send_are_ignored() {
        let text = r#"{"kind":"event","msg":"exit_standby","cat":"FUTURE","ts":"soon","new":1}"#;
        assert_eq!(
            parse(text).unwrap(),
            Incoming::Event {
                msg: "exit_standby".into(),
                data: None,
            }
        );
    }

    #[test]
    fn an_event() {
        let text = r#"{"kind":"event","msg":"enter_standby","cat":"REMOTE"}"#;
        assert_eq!(
            parse(text).unwrap(),
            Incoming::Event {
                msg: "enter_standby".into(),
                data: None,
            }
        );
    }

    #[test]
    fn unknown_fields_are_accepted() {
        let text = r#"{"kind":"event","msg":"connect","msg_data":{},"new_field":1}"#;
        assert!(parse(text).is_ok());
    }

    #[test]
    fn not_json() {
        assert_eq!(
            error("not json"),
            ParseError {
                id: None,
                reason: "not a valid JSON message"
            }
        );
    }

    #[test]
    fn json_of_the_wrong_shape_reports_the_id() {
        // `msg` must be a string.
        let e = error(r#"{"kind":"req","id":4,"msg":17}"#);
        assert_eq!(e.id, Some(4));
        assert_eq!(e.reason, "not a valid JSON message");
        assert_eq!(error("[1,2]").id, None);
    }

    #[test]
    fn kind_is_required_and_checked() {
        assert_eq!(error(r#"{"id":5,"msg":"x"}"#).reason, "missing field: kind");
        let e = error(r#"{"kind":"request","id":5,"msg":"x"}"#);
        assert_eq!(e.reason, "invalid field: kind");
        assert_eq!(e.id, Some(5));
    }

    #[test]
    fn a_request_needs_id_and_msg() {
        assert_eq!(
            error(r#"{"kind":"req","msg":"x"}"#),
            ParseError {
                id: None,
                reason: "missing field: id"
            }
        );
        assert_eq!(
            error(r#"{"kind":"req","id":5}"#),
            ParseError {
                id: Some(5),
                reason: "missing field: msg"
            }
        );
        assert_eq!(
            error(r#"{"kind":"req","id":5,"msg":""}"#).reason,
            "missing field: msg"
        );
    }

    #[test]
    fn a_response_needs_req_id_and_code() {
        assert_eq!(
            error(r#"{"kind":"resp","msg":"version","code":200}"#).reason,
            "missing field: req_id"
        );
        assert_eq!(
            error(r#"{"kind":"resp","req_id":1,"msg":"version"}"#).reason,
            "missing field: code"
        );
    }

    #[test]
    fn an_event_needs_msg() {
        assert_eq!(error(r#"{"kind":"event"}"#).reason, "missing field: msg");
    }
}
