//! The canonical model of a Codabra application.
//!
//! Configuration files are compiled into an [`Application`]: every name is resolved, every
//! expression is typed and every implicit behaviour (identifiers, timestamps, request bodies,
//! status codes) is spelled out. Target packs render this model, and only this model, into a
//! language or framework, so two targets that render the same [`Application`] expose the same
//! HTTP behaviour. The semantics every target must honour are documented on each type and in
//! [`http`].
//!
//! The model is serialisable to JSON (`codabra inspect`) and versioned by [`IR_VERSION`]: a
//! target pack declares the version it understands.

pub mod api;
pub mod auth;
pub mod expr;
pub mod http;
pub mod logic;
pub mod model;
pub mod naming;
pub mod policy;
pub mod types;
pub mod view;

use serde::Serialize;

pub use api::{AccountAction, Action, Endpoint, Method, Param, Path, Segment};
pub use auth::Auth;
pub use expr::{BinaryOp, Builtin, Expr, ExprKind, Literal, UnaryOp};
pub use logic::{Assignment, Function, Order, Step};
pub use model::{DefaultValue, Enum, Field, Generated, Model, Relation, Rule, RuleKind, Visibility};
pub use policy::{EventHandler, ModelEvent, Policy, PolicyAction, PolicyRule};
pub use types::Type;
pub use view::{Component, ComponentKind, View};

/// Version of this model. A target pack states the version it renders; the engine refuses a
/// pack written for another version.
pub const IR_VERSION: u32 = 1;

/// A whole application, ready to be rendered by any target.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Application {
    pub ir_version: u32,
    pub name: String,
    /// Built-in feature kits that were expanded into this application, in dependency order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub features: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub enums: Vec<Enum>,
    pub models: Vec<Model>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auth: Option<Auth>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub functions: Vec<Function>,
    pub endpoints: Vec<Endpoint>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub policies: Vec<Policy>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub events: Vec<EventHandler>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub views: Vec<View>,
}

impl Application {
    pub fn model(&self, name: &str) -> Option<&Model> {
        self.models.iter().find(|model| model.name == name)
    }

    pub fn function(&self, name: &str) -> Option<&Function> {
        self.functions.iter().find(|function| function.name == name)
    }

    pub fn policy(&self, name: &str) -> Option<&Policy> {
        self.policies.iter().find(|policy| policy.name == name)
    }

    pub fn enumeration(&self, name: &str) -> Option<&Enum> {
        self.enums.iter().find(|enumeration| enumeration.name == name)
    }
}
