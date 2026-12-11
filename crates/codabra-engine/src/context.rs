//! The data templates read.
//!
//! The context is a stable, documented view of the application model, shaped for code
//! generation: types are objects (`{ name, optional, model, enum, item, spelling }`),
//! expressions are trees, every binding of a function gets a unique local name in the pack's
//! naming convention, and call arguments are in parameter order. Templates never see the
//! model's Rust types, so the model can evolve without breaking packs.

use std::collections::{BTreeSet, HashMap};

use codabra_ir::{
    AccountAction, Action, Application, Assignment, BinaryOp, Builtin, DefaultValue, Endpoint, Expr, ExprKind, Field, Function, Generated,
    Literal, Model, ModelEvent, Param, Policy, PolicyAction, Relation, Rule, RuleKind, Segment, Step, Type, UnaryOp, Visibility, http,
    naming,
};
use serde_json::{Map, Value, json};

use crate::names::Names;

/// The target being generated.
#[derive(Debug, Clone)]
pub struct TargetInfo {
    pub name: String,
    pub pack: String,
    /// Output directory, relative to the project root, with `/` separators.
    pub output: String,
    pub database: String,
    pub port: u16,
    pub options: Map<String, Value>,
}

/// The whole context of one target.
pub fn build(app: &Application, target: &TargetInfo, versions: &indexmap::IndexMap<String, String>, names: &Names) -> Value {
    let builder = Builder { app, names };
    json!({
        "app": builder.app(),
        "target": {
            "name": target.name,
            "pack": target.pack,
            "output": target.output,
            "database": target.database,
            "port": target.port,
            "options": target.options,
        },
        "versions": versions,
        "codabra": { "version": env!("CARGO_PKG_VERSION") },
        "http": http_constants(),
    })
}

fn http_constants() -> Value {
    let kinds = [
        http::INVALID_JSON,
        http::UNAUTHORIZED,
        http::INVALID_CREDENTIALS,
        http::FORBIDDEN,
        http::NOT_FOUND,
        http::CONFLICT,
        http::VALIDATION_FAILED,
        http::INTERNAL_ERROR,
    ];
    let errors: Map<String, Value> = kinds
        .iter()
        .map(|kind| (kind.code.to_owned(), json!({ "status": kind.status, "code": kind.code, "message": kind.message })))
        .collect();
    let argon2 = codabra_ir::auth::ARGON2;
    json!({
        "errors": errors,
        "messages": { "required": http::REQUIRED, "unknown_field": http::UNKNOWN_FIELD, "taken": http::TAKEN },
        "patterns": { "email": codabra_ir::model::EMAIL_PATTERN, "url": codabra_ir::model::URL_PATTERN },
        "datetime_format": http::DATETIME_FORMAT,
        "sessions_table": codabra_ir::auth::SESSIONS_TABLE,
        "argon2": argon2,
    })
}

struct Builder<'a> {
    app: &'a Application,
    names: &'a Names,
}

impl Builder<'_> {
    fn app(&self) -> Value {
        let app = self.app;
        let endpoint_names = endpoint_names(&app.endpoints);
        let slots = slots(&app.endpoints);
        json!({
            "name": app.name,
            "features": app.features,
            "enums": app.enums.iter().map(|item| json!({ "name": item.name, "values": item.values })).collect::<Vec<_>>(),
            "models": app.models.iter().map(|model| self.model(model)).collect::<Vec<_>>(),
            "auth": app.auth.as_ref().map(|auth| {
                let model = app.model(&auth.model);
                json!({
                    "model": auth.model,
                    "table": model.map(|model| model.table.clone()),
                    "identifier": auth.identifier,
                    "identifier_column": naming::snake_case(&auth.identifier),
                    "password": auth.password,
                    "password_column": naming::snake_case(&auth.password),
                    "session_days": auth.session_days,
                })
            }),
            "functions": app.functions.iter().map(|function| self.function(function)).collect::<Vec<_>>(),
            "endpoints": app
                .endpoints
                .iter()
                .zip(&endpoint_names)
                .zip(&slots)
                .map(|((endpoint, name), slots)| self.endpoint(endpoint, name, slots))
                .collect::<Vec<_>>(),
            "routes": routes(&app.endpoints, &endpoint_names, &slots),
            "policies": app.policies.iter().map(|policy| self.policy(policy)).collect::<Vec<_>>(),
            "events": app.events.iter().map(|event| json!({ "model": event.model, "event": event_name(event.event), "function": event.function })).collect::<Vec<_>>(),
            "views": app.views,
        })
    }

    fn model(&self, model: &Model) -> Value {
        let auth = self.app.auth.as_ref().filter(|auth| auth.model == model.name);
        let fields: Vec<Value> = model.fields.iter().map(|field| self.field(model, field)).collect();
        let events = |kind: ModelEvent| -> Vec<&str> {
            self.app
                .events
                .iter()
                .filter(|event| event.model == model.name && event.event == kind)
                .map(|event| event.function.as_str())
                .collect()
        };
        json!({
            "name": model.name,
            "plural": naming::plural(&model.name),
            "table": model.table,
            "owner": model.owner,
            "description": model.description,
            "fields": fields,
            "columns": model.fields.iter().filter(|field| field.is_column()).map(|field| naming::snake_case(&field.name)).collect::<Vec<_>>(),
            "unique": model.fields.iter().filter(|field| field.unique && field.is_column()).map(|field| field.name.clone()).collect::<Vec<_>>(),
            "has_password": model.fields.iter().any(|field| field.ty == Type::Password),
            "timestamps": model.fields.iter().any(|field| field.generated == Some(Generated::CreatedAt)),
            "is_account": auth.is_some(),
            "events": {
                "created": events(ModelEvent::Created),
                "updated": events(ModelEvent::Updated),
                "deleted": events(ModelEvent::Deleted),
            },
        })
    }

    fn field(&self, model: &Model, field: &Field) -> Value {
        let identifier = self.app.auth.as_ref().is_some_and(|auth| auth.model == model.name && auth.identifier == field.name);
        let (relation, references) = match &field.relation {
            Some(Relation::BelongsTo { model }) => {
                (json!({ "kind": "belongs_to", "model": model }), self.app.model(model).map(|m| m.table.clone()))
            }
            Some(Relation::HasMany { model, via }) => (json!({ "kind": "has_many", "model": model, "via": via }), None),
            Some(Relation::ManyToMany { model }) => (json!({ "kind": "many_to_many", "model": model }), None),
            None => (Value::Null, None),
        };
        json!({
            "name": field.name,
            "column": naming::snake_case(&field.name),
            "type": ty(&field.value_type()),
            "optional": field.optional,
            "unique": field.unique,
            "default": field.default.as_ref().map(default_value),
            "generated": field.generated.map(|generated| match generated {
                Generated::Uuid => "uuid",
                Generated::CreatedAt => "created_at",
                Generated::UpdatedAt => "updated_at",
            }),
            "relation": relation,
            "references": references,
            "visibility": visibility_name(field.visibility),
            "readable": field.visibility.readable(),
            "writable": field.visibility.writable(),
            "rules": field.rules.iter().map(rule).collect::<Vec<_>>(),
            "is_column": field.is_column(),
            "added_column": added_column(field, references.as_deref(), identifier),
            "required_on_create": field.required_on_create(),
            "is_identifier": identifier,
            "is_password": field.ty == Type::Password,
            "is_owner": model.owner.as_deref() == Some(field.name.as_str()),
            "description": field.description,
        })
    }

    fn function(&self, function: &Function) -> Value {
        // Two passes: the first finds which bindings are read, the second marks the others
        // unused (Go refuses unused variables; other languages may drop them).
        let mut first = Scope::for_function(self, function);
        let _ = first.steps(self, &function.steps);
        let used = first.used.clone();
        let mut scope = Scope::for_function(self, function);
        scope.read = Some(used);
        let params: Vec<Value> = function
            .params
            .iter()
            .zip(scope.frames.last().map(Vec::as_slice).unwrap_or_default())
            .map(|(param, binding)| json!({ "name": param.name, "local": binding.local, "type": ty(&binding.declared), "optional": param.optional }))
            .collect();
        let steps = scope.steps(self, &function.steps);
        json!({
            "name": function.name,
            "description": function.description,
            "params": params,
            "returns": function.returns.as_ref().map(ty),
            "steps": steps,
            "terminates": terminates(&function.steps),
            "uses_user": scope.used.contains("user"),
            "writes": writes(&function.steps),
        })
    }

    fn endpoint(&self, endpoint: &Endpoint, name: &str, slots: &[Option<String>]) -> Value {
        let model_name = match &endpoint.action {
            Action::List { model, .. }
            | Action::Get { model, .. }
            | Action::Create { model }
            | Action::Update { model, .. }
            | Action::Delete { model, .. } => Some(model.as_str()),
            _ => None,
        };
        let model = model_name.and_then(|name| self.app.model(name));
        let crud_body = matches!(endpoint.action, Action::Create { .. } | Action::Update { .. });
        let param = |param: &Param, body: bool| -> Value {
            let field = model.and_then(|model| model.field(&param.name));
            // A body field accepts null when its model field is optional; any other input
            // when it is optional itself.
            let nullable = if body && crud_body { field.is_some_and(|field| field.optional) } else { param.optional };
            json!({
                "name": param.name,
                "local": self.names.local(&param.name),
                "column": naming::snake_case(&param.name),
                "type": ty(&param.ty),
                "optional": param.optional,
                "required": !param.optional,
                "nullable": nullable,
                "rules": param.rules.iter().map(rule).collect::<Vec<_>>(),
                "is_password": param.ty == Type::Password,
                "references": match field.and_then(|field| field.relation.as_ref()) {
                    Some(Relation::BelongsTo { model }) => Some(model.as_str()),
                    _ => None,
                },
            })
        };
        let action = match &endpoint.action {
            Action::List { model, filters } => json!({ "kind": "list", "model": model, "filters": filters }),
            Action::Get { model, id_param } => json!({ "kind": "get", "model": model, "id_param": id_param }),
            Action::Create { model } => json!({ "kind": "create", "model": model }),
            Action::Update { model, id_param } => json!({ "kind": "update", "model": model, "id_param": id_param }),
            Action::Delete { model, id_param } => json!({ "kind": "delete", "model": model, "id_param": id_param }),
            Action::Run { function, args } => {
                let mut scope = Scope::for_request(self, endpoint);
                let callee = self.app.function(function);
                json!({
                    "kind": "run",
                    "function": function,
                    "args": scope.call_args(self, callee, args),
                    "returns": callee.and_then(|callee| callee.returns.as_ref()).map(ty),
                    "uses_user": scope.used.contains("user"),
                    "reads": scope.used.iter().filter(|local| *local != "user").collect::<Vec<_>>(),
                })
            }
            Action::Redirect { location } => json!({ "kind": "redirect", "location": location }),
            Action::Account { operation } => json!({ "kind": "account", "operation": account_name(*operation) }),
        };
        json!({
            "name": name,
            "key": endpoint.key(),
            "method": endpoint.method.to_string(),
            "path": endpoint.path.to_string(),
            "segments": endpoint.path.segments.iter().zip(slots).map(|(segment, slot)| match segment {
                Segment::Literal(text) => json!({ "literal": text }),
                Segment::Param(name) => json!({ "param": name, "slot": slot }),
            }).collect::<Vec<_>>(),
            "params": endpoint.params.iter().map(|item| param(item, false)).collect::<Vec<_>>(),
            "query": endpoint.query.iter().map(|item| param(item, false)).collect::<Vec<_>>(),
            "body": endpoint.body.iter().map(|item| param(item, true)).collect::<Vec<_>>(),
            "action": action,
            "model": model_name,
            "auth": endpoint.auth,
            "policy": endpoint.policy,
            "status": endpoint.status,
            "description": endpoint.description,
        })
    }

    fn policy(&self, policy: &Policy) -> Value {
        let mut scope = Scope::default();
        if let Some(auth) = &self.app.auth {
            scope.bind_special("user", Type::optional(Type::Model(auth.model.clone())), "user");
        }
        scope.bind_special("resource", Type::Model(policy.model.clone()), "resource");
        let mut by_action = Map::new();
        for action in [PolicyAction::Read, PolicyAction::Create, PolicyAction::Update, PolicyAction::Delete] {
            let conditions: Vec<Value> = policy
                .rules
                .iter()
                .filter(|rule| rule.actions.contains(&action))
                .map(|rule| rule.condition.as_ref().map_or(Value::Null, |condition| scope.expr(self, condition)))
                .collect();
            by_action.insert(policy_action_name(action).into(), Value::Array(conditions));
        }
        json!({
            "name": policy.name,
            "model": policy.model,
            "actions": by_action,
            "uses_user": scope.used.contains("user"),
        })
    }
}

/// A name visible to an expression.
#[derive(Debug, Clone)]
struct Binding {
    name: String,
    local: String,
    declared: Type,
    /// `param`, `local`, `user` or `resource`.
    kind: &'static str,
}

#[derive(Debug, Default)]
struct Scope {
    frames: Vec<Vec<Binding>>,
    /// Locals already given out in the function, to keep each one unique.
    taken: BTreeSet<String>,
    /// Locals read so far.
    used: BTreeSet<String>,
    /// Locals read anywhere in the function (from a first pass); `None` during that pass.
    read: Option<BTreeSet<String>>,
}

impl Scope {
    fn for_function(builder: &Builder<'_>, function: &Function) -> Scope {
        let mut scope = Scope::default();
        if let Some(auth) = &builder.app.auth {
            scope.bind_special("user", Type::optional(Type::Model(auth.model.clone())), "user");
        }
        scope.frames.push(Vec::new());
        for param in &function.params {
            let declared = if param.optional { Type::optional(param.ty.clone()) } else { param.ty.clone() };
            scope.bind(builder, &param.name, declared, "param");
        }
        scope
    }

    fn for_request(builder: &Builder<'_>, endpoint: &Endpoint) -> Scope {
        let mut scope = Scope::default();
        if let Some(auth) = &builder.app.auth {
            scope.bind_special("user", Type::optional(Type::Model(auth.model.clone())), "user");
        }
        scope.frames.push(Vec::new());
        for param in endpoint.params.iter().chain(&endpoint.query).chain(&endpoint.body) {
            let declared = if param.optional { Type::optional(param.ty.clone()) } else { param.ty.clone() };
            scope.bind(builder, &param.name, declared, "param");
        }
        scope
    }

    /// `user` and `resource`: names the pack spells itself.
    fn bind_special(&mut self, name: &str, declared: Type, kind: &'static str) {
        if self.frames.is_empty() {
            self.frames.push(Vec::new());
        }
        self.taken.insert(name.into());
        if let Some(frame) = self.frames.last_mut() {
            frame.push(Binding { name: name.into(), local: name.into(), declared, kind });
        }
    }

    fn bind(&mut self, builder: &Builder<'_>, name: &str, declared: Type, kind: &'static str) -> String {
        let base = builder.names.local(name);
        let mut local = base.clone();
        let mut counter = 2;
        while self.taken.contains(&local) {
            local = format!("{base}{counter}");
            counter += 1;
        }
        self.taken.insert(local.clone());
        if let Some(frame) = self.frames.last_mut() {
            frame.push(Binding { name: name.into(), local: local.clone(), declared, kind });
        }
        local
    }

    fn lookup(&self, name: &str) -> Option<&Binding> {
        self.frames.iter().rev().flat_map(|frame| frame.iter().rev()).find(|binding| binding.name == name)
    }

    fn is_read(&self, local: &str) -> bool {
        self.read.as_ref().is_none_or(|read| read.contains(local))
    }

    fn steps(&mut self, builder: &Builder<'_>, steps: &[Step]) -> Vec<Value> {
        self.frames.push(Vec::new());
        let values = steps.iter().map(|step| self.step(builder, step)).collect();
        self.frames.pop();
        values
    }

    fn bound(&mut self, builder: &Builder<'_>, name: Option<&String>, declared: Type) -> (Value, bool) {
        match name {
            Some(name) => {
                let local = self.bind(builder, name, declared, "local");
                let used = self.is_read(&local);
                (Value::String(local), used)
            }
            None => (Value::Null, false),
        }
    }

    fn step(&mut self, builder: &Builder<'_>, step: &Step) -> Value {
        match step {
            Step::Let { name, value: expr } => {
                let value = self.expr(builder, expr);
                let (local, used) = self.bound(builder, Some(name), expr.ty.clone());
                json!({ "step": "let", "local": local, "used": used, "type": ty(&expr.ty), "value": value })
            }
            Step::Find { name, model, filter } => {
                let filter = self.assignments(builder, model, filter);
                let (local, used) = self.bound(builder, Some(name), Type::optional(Type::Model(model.clone())));
                json!({ "step": "find", "local": local, "used": used, "model": model, "filter": filter })
            }
            Step::List { name, model, filter, order, limit } => {
                let filter = self.assignments(builder, model, filter);
                let limit = limit.as_ref().map(|limit| self.expr(builder, limit));
                let (local, used) = self.bound(builder, Some(name), Type::list(Type::Model(model.clone())));
                let order: Vec<Value> = order
                    .iter()
                    .map(
                        |order| json!({ "field": order.field, "column": naming::snake_case(&order.field), "descending": order.descending }),
                    )
                    .collect();
                json!({ "step": "list", "local": local, "used": used, "model": model, "filter": filter, "order": order, "limit": limit })
            }
            Step::Create { name, model, data } => {
                let data = self.assignments(builder, model, data);
                let (local, used) = self.bound(builder, name.as_ref(), Type::Model(model.clone()));
                json!({ "step": "create", "local": local, "used": used, "model": model, "data": data })
            }
            Step::Update { name, model, id, data } => {
                let id = self.expr(builder, id);
                let data = self.assignments(builder, model, data);
                let (local, used) = self.bound(builder, name.as_ref(), Type::Model(model.clone()));
                json!({ "step": "update", "local": local, "used": used, "model": model, "id": id, "data": data })
            }
            Step::Delete { model, id } => {
                json!({ "step": "delete", "model": model, "id": self.expr(builder, id) })
            }
            Step::If { condition, then, otherwise } => {
                let condition = self.expr(builder, condition);
                let then_steps = self.steps(builder, then);
                let else_steps = self.steps(builder, otherwise);
                json!({
                    "step": "if",
                    "condition": condition,
                    "then": then_steps,
                    "else": else_steps,
                    "then_terminates": terminates(then),
                    "else_terminates": terminates(otherwise),
                })
            }
            Step::Call { name, function, args } => {
                let callee = builder.app.function(function);
                let args = self.call_args(builder, callee, args);
                let returns = callee.and_then(|callee| callee.returns.clone());
                let (local, used) = self.bound(builder, name.as_ref(), returns.clone().unwrap_or(Type::Null));
                json!({ "step": "call", "local": local, "used": used, "function": function, "args": args, "returns": returns.as_ref().map(ty) })
            }
            Step::Fail { status, code, message } => json!({ "step": "fail", "status": status, "code": code, "message": message }),
            Step::Return { value } => json!({ "step": "return", "value": value.as_ref().map(|value| self.expr(builder, value)) }),
        }
    }

    /// Arguments in the callee's parameter order; an omitted optional parameter is `null`.
    fn call_args(&mut self, builder: &Builder<'_>, callee: Option<&Function>, args: &[Assignment]) -> Vec<Value> {
        let Some(callee) = callee else { return Vec::new() };
        callee
            .params
            .iter()
            .map(|param| {
                let declared = if param.optional { Type::optional(param.ty.clone()) } else { param.ty.clone() };
                let value = args.iter().find(|arg| arg.field == param.name).map_or(Value::Null, |arg| self.expr(builder, &arg.value));
                json!({ "name": param.name, "type": ty(&declared), "value": value })
            })
            .collect()
    }

    fn assignments(&mut self, builder: &Builder<'_>, model: &str, assignments: &[Assignment]) -> Vec<Value> {
        let model = builder.app.model(model);
        assignments
            .iter()
            .map(|assignment| {
                let field = model.and_then(|model| model.field(&assignment.field));
                json!({
                    "field": assignment.field,
                    "column": naming::snake_case(&assignment.field),
                    "type": field.map(|field| ty(&field.value_type())),
                    "is_password": field.is_some_and(|field| field.ty == Type::Password),
                    "value": self.expr(builder, &assignment.value),
                })
            })
            .collect()
    }

    fn expr(&mut self, builder: &Builder<'_>, expr: &Expr) -> Value {
        let mut value = match &expr.kind {
            ExprKind::Literal(literal) => {
                let (kind, value) = match literal {
                    Literal::Null => ("null", Value::Null),
                    Literal::Bool(value) => ("bool", json!(value)),
                    Literal::Int(value) => ("int", json!(value)),
                    Literal::Float(value) => ("float", json!(value)),
                    Literal::String(value) => ("string", json!(value)),
                };
                json!({ "kind": "literal", "literal": kind, "value": value })
            }
            ExprKind::Var(name) => match self.lookup(name).cloned() {
                Some(binding) => {
                    self.used.insert(binding.local.clone());
                    json!({
                        "kind": "var",
                        "name": name,
                        "local": binding.local,
                        "binding": binding.kind,
                        "declared": ty(&binding.declared),
                        "narrowed": binding.declared.is_optional() && !expr.ty.is_optional(),
                    })
                }
                None => {
                    json!({ "kind": "var", "name": name, "local": builder.names.local(name), "binding": "unknown", "declared": ty(&expr.ty), "narrowed": false })
                }
            },
            ExprKind::Member { object, field } => {
                let model = match object.ty.non_null() {
                    Type::Model(model) => builder.app.model(model),
                    _ => None,
                };
                let declared = model.and_then(|model| model.field(field));
                json!({
                    "kind": "member",
                    "object": self.expr(builder, object),
                    "field": field,
                    "column": naming::snake_case(field),
                    "model": model.map(|model| model.name.clone()),
                    "field_optional": declared.is_some_and(|field| field.optional),
                    "field_type": declared.map(|field| ty(&field.value_type())),
                })
            }
            ExprKind::Unary { op, operand } => json!({ "kind": "unary", "op": unary_name(*op), "operand": self.expr(builder, operand) }),
            ExprKind::Binary { op, left, right } => {
                json!({ "kind": "binary", "op": op_name(*op), "left": self.expr(builder, left), "right": self.expr(builder, right) })
            }
            ExprKind::Call { function, args } => json!({
                "kind": "call",
                "function": builtin_name(*function),
                "args": args.iter().map(|arg| self.expr(builder, arg)).collect::<Vec<_>>(),
            }),
            ExprKind::List(items) => {
                json!({ "kind": "list", "items": items.iter().map(|item| self.expr(builder, item)).collect::<Vec<_>>() })
            }
        };
        if let Value::Object(map) = &mut value {
            map.insert("type".into(), ty(&expr.ty));
            map.insert("source".into(), Value::String(expr.to_string()));
        }
        value
    }
}

/// `{ name, optional, spelling, model?, enum?, item? }`.
pub fn ty(ty: &Type) -> Value {
    let mut map = Map::new();
    let base = ty.non_null();
    let name = match base {
        Type::List(item) => {
            map.insert("item".into(), self::ty(item));
            "list".to_owned()
        }
        Type::Enum(name) => {
            map.insert("enum".into(), json!(name));
            "enum".to_owned()
        }
        Type::Model(name) => {
            map.insert("model".into(), json!(name));
            "model".to_owned()
        }
        Type::Null => "null".to_owned(),
        scalar => scalar.to_string(),
    };
    map.insert("name".into(), Value::String(name));
    map.insert("optional".into(), json!(ty.is_optional()));
    map.insert("spelling".into(), json!(ty.to_string()));
    Value::Object(map)
}

fn rule(rule: &Rule) -> Value {
    let value = match &rule.kind {
        RuleKind::NotBlank | RuleKind::Email | RuleKind::Url => Value::Null,
        RuleKind::MinLength(n) | RuleKind::MaxLength(n) => json!(n),
        RuleKind::Min(n) | RuleKind::Max(n) => json!(n),
        RuleKind::Pattern(pattern) => json!(pattern),
    };
    json!({ "rule": rule_name(&rule.kind), "value": value, "message": rule.message() })
}

/// How the application adds the column of `field` to a table an earlier version created: its
/// SQLite definition, and whether rows already there would need a value the specification does
/// not give (a required field without a constant default), in which case they cannot. `null`
/// for the primary key, which every table has from the start.
///
/// SQLite adds no column that is UNIQUE (the application creates an index instead), NOT NULL
/// without a default, or that REFERENCES another table with a default other than NULL.
fn added_column(field: &Field, references: Option<&str>, identifier: bool) -> Value {
    if field.generated == Some(Generated::Uuid) || !field.is_column() {
        return Value::Null;
    }
    let affinity = match field.ty {
        Type::Int | Type::Bool => "INTEGER",
        Type::Float => "REAL",
        _ => "TEXT",
    };
    let mut definition = affinity.to_owned();
    let mut fills = false;
    if !field.optional {
        let literal = match &field.default {
            Some(DefaultValue::String(text)) => Some(format!("'{}'", text.replace('\'', "''"))),
            Some(DefaultValue::Int(n)) => Some(n.to_string()),
            Some(DefaultValue::Float(n)) => Some(n.to_string()),
            Some(DefaultValue::Bool(b)) => Some(if *b { "1" } else { "0" }.to_owned()),
            Some(DefaultValue::Now) | None => None,
        };
        fills = literal.is_none();
        let zero = if affinity == "TEXT" { "''" } else { "0" };
        definition.push_str(&format!(" NOT NULL DEFAULT {}", literal.as_deref().unwrap_or(zero)));
    }
    if identifier {
        definition.push_str(" COLLATE NOCASE");
    }
    if let (Some(table), true) = (references, field.optional) {
        definition.push_str(&format!(" REFERENCES {table} (id) ON DELETE SET NULL"));
    }
    json!({ "definition": definition, "fills": fills })
}

fn default_value(value: &DefaultValue) -> Value {
    match value {
        DefaultValue::String(text) => json!({ "kind": "string", "value": text }),
        DefaultValue::Int(n) => json!({ "kind": "int", "value": n }),
        DefaultValue::Float(n) => json!({ "kind": "float", "value": n }),
        DefaultValue::Bool(b) => json!({ "kind": "bool", "value": b }),
        DefaultValue::Now => json!({ "kind": "now", "value": null }),
    }
}

/// The slot of every path parameter, by endpoint and segment: one name for each position after
/// a given prefix, the parameter name of the first endpoint in path order. Frameworks that route
/// by directories (Next.js) need the same name wherever paths share a prefix.
fn slots(endpoints: &[Endpoint]) -> Vec<Vec<Option<String>>> {
    let mut order: Vec<usize> = (0..endpoints.len()).collect();
    order.sort_by_key(|&index| endpoints[index].path.to_string());
    let mut by_prefix: HashMap<Vec<Option<&str>>, String> = HashMap::new();
    let mut slots = vec![Vec::new(); endpoints.len()];
    for index in order {
        let mut prefix: Vec<Option<&str>> = Vec::new();
        let mut taken: Vec<String> = Vec::new();
        for segment in &endpoints[index].path.segments {
            match segment {
                Segment::Literal(text) => {
                    prefix.push(Some(text));
                    slots[index].push(None);
                }
                Segment::Param(name) => {
                    let slot = by_prefix
                        .entry(prefix.clone())
                        .or_insert_with(|| {
                            let mut slot = name.clone();
                            let mut count = 1;
                            while taken.contains(&slot) {
                                count += 1;
                                slot = format!("{name}{count}");
                            }
                            slot
                        })
                        .clone();
                    taken.push(slot.clone());
                    prefix.push(None);
                    slots[index].push(Some(slot));
                }
            }
        }
    }
    slots
}

/// The distinct paths of the endpoints, with their parameters named by slot, in order of first
/// appearance: one route file per path for frameworks that route by files.
fn routes(endpoints: &[Endpoint], names: &[String], slots: &[Vec<Option<String>>]) -> Vec<Value> {
    let mut routes: Vec<(String, Value, Vec<&str>)> = Vec::new();
    for ((endpoint, name), slots) in endpoints.iter().zip(names).zip(slots) {
        let segments: Vec<Value> = endpoint
            .path
            .segments
            .iter()
            .zip(slots)
            .map(|(segment, slot)| match segment {
                Segment::Literal(text) => json!({ "literal": text }),
                Segment::Param(_) => json!({ "param": slot }),
            })
            .collect();
        let path: String = endpoint
            .path
            .segments
            .iter()
            .zip(slots)
            .map(|(segment, slot)| match segment {
                Segment::Literal(text) => format!("/{text}"),
                Segment::Param(_) => format!("/:{}", slot.as_deref().unwrap_or_default()),
            })
            .collect();
        let path = if path.is_empty() { "/".to_owned() } else { path };
        match routes.iter_mut().find(|(existing, _, _)| *existing == path) {
            Some((_, _, endpoints)) => endpoints.push(name),
            None => routes.push((path, Value::Array(segments), vec![name])),
        }
    }
    routes.into_iter().map(|(path, segments, endpoints)| json!({ "path": path, "segments": segments, "endpoints": endpoints })).collect()
}

/// Unique names of the endpoints: `list_posts`, `get_post`, `run_publish_post`.
fn endpoint_names(endpoints: &[Endpoint]) -> Vec<String> {
    let mut seen: HashMap<String, usize> = HashMap::new();
    endpoints
        .iter()
        .map(|endpoint| {
            let base = match &endpoint.action {
                Action::List { model, .. } => format!("list {}", naming::plural(model)),
                Action::Get { model, .. } => format!("get {model}"),
                Action::Create { model } => format!("create {model}"),
                Action::Update { model, .. } => format!("update {model}"),
                Action::Delete { model, .. } => format!("delete {model}"),
                Action::Run { function, .. } => format!("run {function}"),
                Action::Redirect { .. } => "redirect".into(),
                Action::Account { operation } => format!("account {}", account_name(*operation)),
            };
            let base = naming::snake_case(&base);
            let count = seen.entry(base.clone()).or_insert(0);
            *count += 1;
            if *count == 1 { base } else { format!("{base}_{count}") }
        })
        .collect()
}

/// Whether running these steps always ends with `return` or `fail`.
pub fn terminates(steps: &[Step]) -> bool {
    match steps.last() {
        Some(Step::Return { .. } | Step::Fail { .. }) => true,
        Some(Step::If { then, otherwise, .. }) => terminates(then) && terminates(otherwise),
        _ => false,
    }
}

fn writes(steps: &[Step]) -> bool {
    steps.iter().any(|step| match step {
        Step::Create { .. } | Step::Update { .. } | Step::Delete { .. } | Step::Call { .. } => true,
        Step::If { then, otherwise, .. } => writes(then) || writes(otherwise),
        _ => false,
    })
}

pub fn op_name(op: BinaryOp) -> &'static str {
    match op {
        BinaryOp::Coalesce => "coalesce",
        BinaryOp::Or => "or",
        BinaryOp::And => "and",
        BinaryOp::Eq => "eq",
        BinaryOp::Ne => "ne",
        BinaryOp::Lt => "lt",
        BinaryOp::Le => "le",
        BinaryOp::Gt => "gt",
        BinaryOp::Ge => "ge",
        BinaryOp::In => "in",
        BinaryOp::Add => "add",
        BinaryOp::Sub => "sub",
        BinaryOp::Mul => "mul",
        BinaryOp::Div => "div",
        BinaryOp::Rem => "rem",
    }
}

pub fn unary_name(op: UnaryOp) -> &'static str {
    match op {
        UnaryOp::Not => "not",
        UnaryOp::Neg => "neg",
    }
}

pub fn builtin_name(builtin: Builtin) -> &'static str {
    builtin.name()
}

pub fn rule_name(kind: &RuleKind) -> &'static str {
    kind.name()
}

pub fn step_name(step: &Step) -> &'static str {
    match step {
        Step::Let { .. } => "let",
        Step::Find { .. } => "find",
        Step::List { .. } => "list",
        Step::Create { .. } => "create",
        Step::Update { .. } => "update",
        Step::Delete { .. } => "delete",
        Step::If { .. } => "if",
        Step::Call { .. } => "call",
        Step::Fail { .. } => "fail",
        Step::Return { .. } => "return",
    }
}

pub fn action_name(action: &Action) -> &'static str {
    match action {
        Action::List { .. } => "list",
        Action::Get { .. } => "get",
        Action::Create { .. } => "create",
        Action::Update { .. } => "update",
        Action::Delete { .. } => "delete",
        Action::Run { .. } => "run",
        Action::Redirect { .. } => "redirect",
        Action::Account { .. } => "account",
    }
}

pub fn account_name(operation: AccountAction) -> &'static str {
    match operation {
        AccountAction::Register => "register",
        AccountAction::Login => "login",
        AccountAction::Logout => "logout",
        AccountAction::Me => "me",
    }
}

fn event_name(event: ModelEvent) -> &'static str {
    match event {
        ModelEvent::Created => "created",
        ModelEvent::Updated => "updated",
        ModelEvent::Deleted => "deleted",
    }
}

fn policy_action_name(action: PolicyAction) -> &'static str {
    match action {
        PolicyAction::Read => "read",
        PolicyAction::Create => "create",
        PolicyAction::Update => "update",
        PolicyAction::Delete => "delete",
    }
}

fn visibility_name(visibility: Visibility) -> &'static str {
    match visibility {
        Visibility::Public => "public",
        Visibility::ReadOnly => "read_only",
        Visibility::WriteOnly => "write_only",
        Visibility::Hidden => "hidden",
    }
}
