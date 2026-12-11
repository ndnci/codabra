//! Authorization policies and model events.

use serde::Serialize;

use crate::expr::Expr;

/// Rules deciding who may do what with the records of one model. Anything no rule allows is
/// denied (403).
///
/// Conditions see `user` (the authenticated account, `null` for anonymous requests) and, except
/// for `create`, `resource` (the record). For `read` on a list endpoint, the condition filters
/// the returned records.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Policy {
    pub name: String,
    pub model: String,
    pub rules: Vec<PolicyRule>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PolicyRule {
    pub actions: Vec<PolicyAction>,
    /// Always allowed when absent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub condition: Option<Expr>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PolicyAction {
    /// `list` and `get` endpoints.
    Read,
    Create,
    Update,
    Delete,
}

impl PolicyAction {
    pub fn parse(text: &str) -> Option<PolicyAction> {
        Some(match text {
            "read" => PolicyAction::Read,
            "create" => PolicyAction::Create,
            "update" => PolicyAction::Update,
            "delete" => PolicyAction::Delete,
            _ => return None,
        })
    }
}

/// A function called after a record is written, in the same transaction. It receives the
/// record (for `deleted`, as it was before deletion) as its only argument.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EventHandler {
    pub model: String,
    pub event: ModelEvent,
    pub function: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelEvent {
    Created,
    Updated,
    Deleted,
}

impl ModelEvent {
    pub fn parse(text: &str) -> Option<ModelEvent> {
        Some(match text {
            "created" => ModelEvent::Created,
            "updated" => ModelEvent::Updated,
            "deleted" => ModelEvent::Deleted,
            _ => return None,
        })
    }
}
