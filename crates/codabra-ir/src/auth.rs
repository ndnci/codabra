//! Authentication.
//!
//! Accounts are records of one model. A client signs in with an identifier field and a
//! password field and receives an opaque session token: 32 random bytes, base64url-encoded.
//! Targets store only the SHA-256 hash of each token, in a table named `codabra_sessions`
//! (`token_hash`, `account_id`, `created_at`, `expires_at`). Requests authenticate with the
//! header `Authorization: Bearer <token>`. Sessions last [`Auth::session_days`] days.
//! Passwords are hashed with Argon2id with the parameters of [`ARGON2`], in the PHC string
//! format, so any target verifies a hash written by another one. The identifier is compared
//! case-insensitively for ASCII letters, on sign-in and in its unique constraint.

use serde::Serialize;

/// Argon2id cost parameters: memory in KiB, iterations, parallelism, salt and hash lengths in
/// bytes (the OWASP recommendation).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Argon2 {
    pub memory: u32,
    pub iterations: u32,
    pub parallelism: u32,
    pub salt_length: u32,
    pub hash_length: u32,
}

pub const ARGON2: Argon2 = Argon2 { memory: 19_456, iterations: 2, parallelism: 1, salt_length: 16, hash_length: 32 };

/// Name of the table that stores sessions.
pub const SESSIONS_TABLE: &str = "codabra_sessions";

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
