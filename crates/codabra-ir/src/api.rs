//! HTTP endpoints.

use std::fmt;

use serde::{Serialize, Serializer};

use crate::logic::Assignment;
use crate::model::Rule;
use crate::types::Type;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Endpoint {
    pub method: Method,
    pub path: Path,
    /// Path parameters, in path order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<Param>,
    /// Query parameters; each one is optional.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub query: Vec<Param>,
    /// Fields of the JSON request body. Unknown fields are rejected with 422.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub body: Vec<Param>,
    pub action: Action,
    /// Requests without a valid session token are rejected with 401.
    pub auth: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub policy: Option<String>,
    /// Status of a successful response.
    pub status: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

impl Endpoint {
    /// `GET /api/users/:id`: how endpoints are named in configuration and messages.
    pub fn key(&self) -> String {
        format!("{} {}", self.method, self.path)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Method {
    Get,
    Post,
    Put,
    Patch,
    Delete,
}

impl Method {
    pub fn parse(text: &str) -> Option<Method> {
        Some(match text {
            "GET" => Method::Get,
            "POST" => Method::Post,
            "PUT" => Method::Put,
            "PATCH" => Method::Patch,
            "DELETE" => Method::Delete,
            _ => return None,
        })
    }
}

impl fmt::Display for Method {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Method::Get => "GET",
            Method::Post => "POST",
            Method::Put => "PUT",
            Method::Patch => "PATCH",
            Method::Delete => "DELETE",
        })
    }
}

/// A URL path made of literal segments and `:name` parameters. Serialised as `/api/users/:id`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Path {
    pub segments: Vec<Segment>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Segment {
    Literal(String),
    Param(String),
}

impl Path {
    pub fn params(&self) -> impl Iterator<Item = &str> {
        self.segments.iter().filter_map(|segment| match segment {
            Segment::Param(name) => Some(name.as_str()),
            Segment::Literal(_) => None,
        })
    }

    /// The path with every parameter replaced by `:`: two paths with the same shape match the
    /// same requests.
    pub fn shape(&self) -> String {
        let mut shape = String::new();
        for segment in &self.segments {
            shape.push('/');
            match segment {
                Segment::Literal(text) => shape.push_str(text),
                Segment::Param(_) => shape.push(':'),
            }
        }
        if shape.is_empty() { "/".into() } else { shape }
    }
}

impl fmt::Display for Path {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.segments.is_empty() {
            return f.write_str("/");
        }
        for segment in &self.segments {
            match segment {
                Segment::Literal(text) => write!(f, "/{text}")?,
                Segment::Param(name) => write!(f, "/:{name}")?,
            }
        }
        Ok(())
    }
}

impl Serialize for Path {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

/// A named, typed input: a path, query or body parameter, or a function parameter.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Param {
    pub name: String,
    #[serde(rename = "type")]
    pub ty: Type,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub optional: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<Rule>,
}

/// What an endpoint does. CRUD actions follow [`crate::http`] exactly.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Action {
    /// Records whose fields equal the path and query parameters named in `filters` (a query
    /// parameter missing from the request does not filter), with the read rule of the policy
    /// applied to each record.
    List {
        model: String,
        filters: Vec<String>,
    },
    /// The record whose id is the path parameter `id_param`.
    Get {
        model: String,
        id_param: String,
    },
    Create {
        model: String,
    },
    /// Partial update: fields missing from the body are left unchanged, for PUT and PATCH alike.
    Update {
        model: String,
        id_param: String,
    },
    Delete {
        model: String,
        id_param: String,
    },
    /// Calls a function with arguments taken from the request; responds with its return value,
    /// or with an empty body (204) when it returns nothing.
    Run {
        function: String,
        args: Vec<Assignment>,
    },
    Redirect {
        location: String,
    },
    Account {
        operation: AccountAction,
    },
}

/// Operations on the authentication model (see [`crate::auth`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AccountAction {
    /// Creates an account and a session; responds 201 with `{ "token", "account" }`.
    Register,
    /// Checks the identifier and password; responds 200 with `{ "token", "account" }`, or 401
    /// with the code `invalid_credentials`.
    Login,
    /// Ends the current session; responds 204.
    Logout,
    /// The authenticated account; responds 200.
    Me,
}

impl AccountAction {
    pub fn parse(text: &str) -> Option<AccountAction> {
        Some(match text {
            "register" => AccountAction::Register,
            "login" => AccountAction::Login,
            "logout" => AccountAction::Logout,
            "me" => AccountAction::Me,
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes_ignore_parameter_names() {
        let a = Path { segments: vec![Segment::Literal("users".into()), Segment::Param("id".into())] };
        let b = Path { segments: vec![Segment::Literal("users".into()), Segment::Param("userId".into())] };
        assert_eq!(a.shape(), b.shape());
        assert_eq!(a.to_string(), "/users/:id");
        assert_eq!(Path { segments: vec![] }.to_string(), "/");
    }
}
