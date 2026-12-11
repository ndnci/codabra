//! Functions: application logic written as a list of steps.

use serde::Serialize;

use crate::expr::Expr;
use crate::types::Type;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Function {
    pub name: String,
    pub params: Vec<crate::api::Param>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub returns: Option<Type>,
    pub steps: Vec<Step>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// One statement. Steps run in order; a step that binds a name makes it visible to the steps
/// after it in the same block (a later binding of the same name replaces it).
///
/// Data steps act on the database within the request's transaction: when a function fails
/// (a `fail` step, a validation error or an unexpected error), every write it made is rolled
/// back.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "step", rename_all = "snake_case")]
pub enum Step {
    Let {
        name: String,
        value: Expr,
    },
    /// The first record matching every filter, or `null`.
    Find {
        name: String,
        model: String,
        filter: Vec<Assignment>,
    },
    /// Every record matching the filters, ordered, at most `limit`.
    List {
        name: String,
        model: String,
        filter: Vec<Assignment>,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        order: Vec<Order>,
        #[serde(skip_serializing_if = "Option::is_none")]
        limit: Option<Expr>,
    },
    /// Validates the values against the model's rules, then inserts the record.
    Create {
        #[serde(skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        model: String,
        data: Vec<Assignment>,
    },
    /// Updates the given fields of the record with this id; fails with 404 if there is none.
    Update {
        #[serde(skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        model: String,
        id: Expr,
        data: Vec<Assignment>,
    },
    /// Deletes the record with this id; fails with 404 if there is none.
    Delete {
        model: String,
        id: Expr,
    },
    If {
        condition: Expr,
        then: Vec<Step>,
        #[serde(rename = "else", skip_serializing_if = "Vec::is_empty")]
        otherwise: Vec<Step>,
    },
    Call {
        #[serde(skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        function: String,
        args: Vec<Assignment>,
    },
    /// Stops the request with an error response (see [`crate::http::error_body`]).
    Fail {
        status: u16,
        code: String,
        message: String,
    },
    Return {
        #[serde(skip_serializing_if = "Option::is_none")]
        value: Option<Expr>,
    },
}

/// `field = value`, in a filter, in the data of a write or in call arguments.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Assignment {
    pub field: String,
    pub value: Expr,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Order {
    pub field: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub descending: bool,
}
