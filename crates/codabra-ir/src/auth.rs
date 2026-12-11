//! Authentication.
//!
//! Accounts are records of one model. A client signs in with an identifier field and a
//! password field and receives an opaque session token: 32 random bytes, base64url-encoded.
//! Targets store only the SHA-256 hash of each token, in a table named `codabra_sessions`
//! (`token_hash`, `account_id`, `created_at`, `expires_at`). Requests authenticate with the
//! header `Authorization: Bearer <token>`. Sessions last [`Auth::session_days`] days.
//! Passwords are hashed with Argon2id (the PHC string format, so any target verifies a hash
//! written by another one).

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Auth {
    /// The account model.
    pub model: String,
    /// A unique `string` field, compared case-insensitively.
    pub identifier: String,
    /// A `password` field.
    pub password: String,
    pub session_days: u32,
}
