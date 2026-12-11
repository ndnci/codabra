//! Checks that a pack can render everything an application uses.

use std::collections::BTreeMap;

use codabra_ir::{Action, Application, Expr, ExprKind, Relation, Step, Type};

use crate::context::{account_name, action_name, builtin_name, op_name, rule_name, step_name, unary_name};
use crate::pack::Capabilities;

/// Every capability a pack can declare, by `[capabilities]` key, in the order the documentation
/// lists them. Packs naming anything else are invalid.
pub const KNOWN: &[(&str, &[&str])] = &[
    ("types", &["string", "text", "int", "float", "bool", "uuid", "date", "datetime", "json", "password", "enum", "list"]),
    ("relations", &["belongs_to", "has_many", "many_to_many"]),
    ("actions", &["list", "get", "create", "update", "delete", "run", "redirect", "account"]),
    ("account", &["register", "login", "logout", "me"]),
    ("steps", &["let", "find", "list", "create", "update", "delete", "if", "call", "fail", "return"]),
    ("operators", &["coalesce", "or", "and", "eq", "ne", "lt", "le", "gt", "ge", "in", "add", "sub", "mul", "div", "rem", "not", "neg"]),
    ("builtins", &["len", "lower", "upper", "trim", "contains", "starts_with", "ends_with", "now", "today", "abs", "min", "max", "round"]),
    ("rules", &["not_blank", "email", "url", "min_length", "max_length", "min", "max", "pattern"]),
];

impl Capabilities {
    /// The lists of names, by `[capabilities]` key, in the order of [`KNOWN`].
    pub fn lists(&self) -> [(&'static str, &[String]); 8] {
        [
            ("types", &self.types),
            ("relations", &self.relations),
            ("actions", &self.actions),
            ("account", &self.account),
            ("steps", &self.steps),
            ("operators", &self.operators),
            ("builtins", &self.builtins),
            ("rules", &self.rules),
        ]
    }

    /// A message naming the first capability that no application can use.
    pub fn unknown(&self) -> Option<String> {
        self.lists().into_iter().zip(KNOWN).find_map(|((key, names), (_, known))| {
            names.iter().find(|name| !known.contains(&name.as_str())).map(|name| format!("capabilities.{key}: unknown `{name}`"))
        })
    }

    /// The switches: `auth`, `policies`, `events`, `views`.
    pub fn switches(&self) -> [(&'static str, bool); 4] {
        [("auth", self.auth), ("policies", self.policies), ("events", self.events), ("views", self.views)]
    }
}

/// One thing the application uses and the pack cannot render, with the first place it is used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unsupported {
    /// `builtin round`, `step list`, `type json`.
    pub feature: String,
    /// `function Summarize`, `model Post`.
    pub at: String,
}

/// Everything `application` uses that `capabilities` does not list.
pub fn check(application: &Application, capabilities: &Capabilities) -> Vec<Unsupported> {
    let mut usage = Usage::default();
    usage.application(application);
    let mut missing = Vec::new();
    for ((group, name), at) in usage.used {
        let supported = match group {
            "type" => capabilities.types.iter().any(|item| item == name.as_str()),
            "relation" => capabilities.relations.iter().any(|item| item == name.as_str()),
            "action" => capabilities.actions.iter().any(|item| item == name.as_str()),
            "account operation" => capabilities.account.iter().any(|item| item == name.as_str()),
            "step" => capabilities.steps.iter().any(|item| item == name.as_str()),
            "operator" => capabilities.operators.iter().any(|item| item == name.as_str()),
            "builtin" => capabilities.builtins.iter().any(|item| item == name.as_str()),
            "rule" => capabilities.rules.iter().any(|item| item == name.as_str()),
            "feature" => match name.as_str() {
                "auth" => capabilities.auth,
                "policies" => capabilities.policies,
                "events" => capabilities.events,
                _ => false,
            },
            _ => false,
        };
        if !supported {
            missing.push(Unsupported { feature: format!("{group} {name}"), at });
        }
    }
    missing
}

#[derive(Default)]
struct Usage {
    /// (group, name) → first place of use.
    used: BTreeMap<(&'static str, String), String>,
}

impl Usage {
    fn add(&mut self, group: &'static str, name: impl Into<String>, at: &str) {
        self.used.entry((group, name.into())).or_insert_with(|| at.to_owned());
    }

    fn application(&mut self, app: &Application) {
        for model in &app.models {
            let at = format!("model {}", model.name);
            for field in &model.fields {
                self.ty(&field.ty, &at);
                if let Some(relation) = &field.relation {
                    let name = match relation {
                        Relation::BelongsTo { .. } => "belongs_to",
                        Relation::HasMany { .. } => "has_many",
                        Relation::ManyToMany { .. } => "many_to_many",
                    };
                    self.add("relation", name, &at);
                }
                for rule in &field.rules {
                    self.add("rule", rule_name(&rule.kind), &at);
                }
            }
        }
        if app.auth.is_some() {
            self.add("feature", "auth", "auth");
        }
        if !app.policies.is_empty() {
            self.add("feature", "policies", "policies");
        }
        if !app.events.is_empty() {
            self.add("feature", "events", "events");
        }
        for policy in &app.policies {
            let at = format!("policy {}", policy.name);
            for rule in &policy.rules {
                if let Some(condition) = &rule.condition {
                    self.expr(condition, &at);
                }
            }
        }
        for function in &app.functions {
            let at = format!("function {}", function.name);
            for param in &function.params {
                self.ty(&param.ty, &at);
            }
            if let Some(returns) = &function.returns {
                self.ty(returns, &at);
            }
            self.steps(&function.steps, &at);
        }
        for endpoint in &app.endpoints {
            let at = format!("endpoint {}", endpoint.key());
            self.add("action", action_name(&endpoint.action), &at);
            if let Action::Account { operation } = &endpoint.action {
                self.add("account operation", account_name(*operation), &at);
            }
            if let Action::Run { args, .. } = &endpoint.action {
                for arg in args {
                    self.expr(&arg.value, &at);
                }
            }
            for param in endpoint.params.iter().chain(&endpoint.query).chain(&endpoint.body) {
                self.ty(&param.ty, &at);
                for rule in &param.rules {
                    self.add("rule", rule_name(&rule.kind), &at);
                }
            }
        }
    }

    fn ty(&mut self, ty: &Type, at: &str) {
        match ty {
            Type::Optional(inner) => self.ty(inner, at),
            Type::List(inner) => {
                self.add("type", "list", at);
                self.ty(inner, at);
            }
            Type::Enum(_) => self.add("type", "enum", at),
            Type::Model(_) | Type::Null => {}
            scalar => self.add("type", scalar.to_string(), at),
        }
    }

    fn steps(&mut self, steps: &[Step], at: &str) {
        for step in steps {
            self.add("step", step_name(step), at);
            match step {
                Step::Let { value, .. } => self.expr(value, at),
                Step::Find { filter, .. } => filter.iter().for_each(|item| self.expr(&item.value, at)),
                Step::List { filter, limit, .. } => {
                    filter.iter().for_each(|item| self.expr(&item.value, at));
                    if let Some(limit) = limit {
                        self.expr(limit, at);
                    }
                }
                Step::Create { data, .. } => data.iter().for_each(|item| self.expr(&item.value, at)),
                Step::Update { id, data, .. } => {
                    self.expr(id, at);
                    data.iter().for_each(|item| self.expr(&item.value, at));
                }
                Step::Delete { id, .. } => self.expr(id, at),
                Step::If { condition, then, otherwise } => {
                    self.expr(condition, at);
                    self.steps(then, at);
                    self.steps(otherwise, at);
                }
                Step::Call { args, .. } => args.iter().for_each(|item| self.expr(&item.value, at)),
                Step::Return { value } => {
                    if let Some(value) = value {
                        self.expr(value, at);
                    }
                }
                Step::Fail { .. } => {}
            }
        }
    }

    fn expr(&mut self, expr: &Expr, at: &str) {
        match &expr.kind {
            ExprKind::Literal(_) | ExprKind::Var(_) => {}
            ExprKind::Member { object, field } => {
                // Reading a has-many relation would need a query: a capability of its own.
                if let Type::List(item) = expr.ty.non_null()
                    && matches!(**item, Type::Model(_))
                {
                    self.add("relation", "has_many access", &format!("{at} ({field})"));
                }
                self.expr(object, at);
            }
            ExprKind::Unary { op, operand } => {
                self.add("operator", unary_name(*op), at);
                self.expr(operand, at);
            }
            ExprKind::Binary { op, left, right } => {
                self.add("operator", op_name(*op), at);
                self.expr(left, at);
                self.expr(right, at);
            }
            ExprKind::Call { function, args } => {
                self.add("builtin", builtin_name(*function), at);
                args.iter().for_each(|arg| self.expr(arg, at));
            }
            ExprKind::List(items) => items.iter().for_each(|item| self.expr(item, at)),
        }
    }
}
