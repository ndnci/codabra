//! HTTP semantics every target implements identically.
//!
//! Requests and responses use JSON (`application/json; charset=utf-8`). A record is a JSON
//! object with its readable fields (see [`crate::Visibility`]) under their configured names; a
//! belongs-to relation is the id of the related record; has-many and many-to-many relations are
//! not included. An optional field without a value is `null`. A `datetime` is written in UTC
//! with milliseconds (`2025-01-31T12:00:00.000Z`, see [`DATETIME_FORMAT`]); a `date` as
//! `YYYY-MM-DD`. A `list` endpoint returns records in the order they were created.
//!
//! In a request body, a field sent as `null` is accepted only when the model field (or the
//! parameter) is optional; otherwise it fails with [`REQUIRED`]. Identifiers in paths, queries
//! and bodies are accepted in any letter case and stored in lowercase. Deleting a record also
//! deletes the records whose required belongs-to field points at it, and clears the optional
//! ones; these cascades do not run event handlers.
//!
//! | Action   | Success                    | Missing record |
//! | -------- | -------------------------- | -------------- |
//! | `list`   | 200, array of records      |                |
//! | `get`    | 200, record                | 404            |
//! | `create` | 201, record                |                |
//! | `update` | 200, record                | 404            |
//! | `delete` | 204, empty body            | 404            |
//!
//! Errors share one body, built by [`error_body`]. Checks run in this order, and the first
//! failure answers:
//! 1. malformed JSON body: 400 `invalid_json`;
//! 2. authentication required and no valid token: 401 `unauthorized`;
//! 3. invalid path parameter (not a UUID where one is expected): 404 `not_found`;
//! 4. missing record: 404 `not_found`;
//! 5. policy denial: 403 `forbidden`;
//! 6. validation of query and body: 422 `validation_failed`, with every failing field;
//! 7. unique constraint violation: 409 `conflict`, with [`TAKEN`] for each field whose value is
//!    already used by another record.
//!
//! Unexpected failures answer 500 `internal_error` without details.

use serde_json::{Map, Value, json};

/// Status and machine-readable code of a failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ErrorKind {
    pub status: u16,
    pub code: &'static str,
    /// Message used when none is given.
    pub message: &'static str,
}

pub const INVALID_JSON: ErrorKind = ErrorKind { status: 400, code: "invalid_json", message: "The request body is not valid JSON." };
pub const UNAUTHORIZED: ErrorKind = ErrorKind { status: 401, code: "unauthorized", message: "Authentication is required." };
pub const INVALID_CREDENTIALS: ErrorKind =
    ErrorKind { status: 401, code: "invalid_credentials", message: "The identifier or the password is incorrect." };
pub const FORBIDDEN: ErrorKind = ErrorKind { status: 403, code: "forbidden", message: "You are not allowed to do this." };
pub const NOT_FOUND: ErrorKind = ErrorKind { status: 404, code: "not_found", message: "Not found." };
pub const CONFLICT: ErrorKind = ErrorKind { status: 409, code: "conflict", message: "A record with this value already exists." };
pub const VALIDATION_FAILED: ErrorKind = ErrorKind { status: 422, code: "validation_failed", message: "The request is invalid." };
pub const INTERNAL_ERROR: ErrorKind = ErrorKind { status: 500, code: "internal_error", message: "Something went wrong." };

/// Message of a missing required field.
pub const REQUIRED: &str = "is required";
/// Message of a field the endpoint does not accept.
pub const UNKNOWN_FIELD: &str = "is not allowed";
/// Message of a unique field whose value another record already has.
pub const TAKEN: &str = "is already taken";

/// `datetime` values in JSON and in storage, as a `strftime` pattern: always UTC, always three
/// fractional digits, so that values sort as text and every target prints the same string.
pub const DATETIME_FORMAT: &str = "%Y-%m-%dT%H:%M:%S%.3fZ";

/// Message of a value of the wrong JSON type.
pub fn type_message(expected: &crate::Type) -> String {
    use crate::Type;
    match expected.non_null() {
        Type::String | Type::Text | Type::Password => "must be a string".into(),
        Type::Int => "must be an integer".into(),
        Type::Float => "must be a number".into(),
        Type::Bool => "must be a boolean".into(),
        Type::Uuid => "must be a UUID".into(),
        Type::Date => "must be a date (YYYY-MM-DD)".into(),
        Type::DateTime => "must be a date and time (RFC 3339)".into(),
        Type::Enum(_) => "must be one of the allowed values".into(),
        Type::Model(_) => "must be the id of an existing record".into(),
        Type::List(_) => "must be an array".into(),
        Type::Json | Type::Optional(_) | Type::Null => "has an invalid value".into(),
    }
}

/// The error body: `{ "error": { "code", "message", "fields"? } }`, where `fields` maps each
/// invalid field to its messages, in rule order.
pub fn error_body(kind: ErrorKind, message: Option<&str>, fields: &[(&str, Vec<String>)]) -> Value {
    let mut error = Map::new();
    error.insert("code".into(), json!(kind.code));
    error.insert("message".into(), json!(message.unwrap_or(kind.message)));
    if !fields.is_empty() {
        let fields: Map<String, Value> = fields.iter().map(|(name, messages)| ((*name).to_string(), json!(messages))).collect();
        error.insert("fields".into(), Value::Object(fields));
    }
    json!({ "error": error })
}

/// The code of a `fail` step that gives a status but no code.
pub fn code_for_status(status: u16) -> &'static str {
    match status {
        400 => "bad_request",
        401 => "unauthorized",
        402 => "payment_required",
        403 => "forbidden",
        404 => "not_found",
        405 => "method_not_allowed",
        409 => "conflict",
        410 => "gone",
        412 => "precondition_failed",
        413 => "payload_too_large",
        415 => "unsupported_media_type",
        422 => "unprocessable",
        423 => "locked",
        429 => "too_many_requests",
        500 => "internal_error",
        501 => "not_implemented",
        502 => "bad_gateway",
        503 => "unavailable",
        504 => "gateway_timeout",
        _ if status < 500 => "client_error",
        _ => "server_error",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_the_shared_error_body() {
        let body = error_body(VALIDATION_FAILED, None, &[("email", vec!["must be a valid email address".into()])]);
        assert_eq!(
            body,
            json!({ "error": { "code": "validation_failed", "message": "The request is invalid.", "fields": { "email": ["must be a valid email address"] } } })
        );
        assert_eq!(
            error_body(NOT_FOUND, Some("No such user."), &[]),
            json!({ "error": { "code": "not_found", "message": "No such user." } })
        );
    }
}
