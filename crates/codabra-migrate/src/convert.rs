//! Converts a project in the old format to the documents of the current format.

use std::path::{Path, PathBuf};

use codabra_config::{
    ComponentSpec, Database, Document, EndpointDetail, EndpointSpec, FailDetail, FailSpec, FieldDetail, FieldSpec, FunctionSpec, ModelSpec,
    OneOrMany, ParamDetail, ParamSpec, PolicyRuleSpec, PolicySpec, ProjectFile, RuleDetail, RuleSpec, Scalar, StepSpec, TargetSpec,
    ViewSpec,
};
use codabra_ir::naming;
use indexmap::IndexMap;
use serde_json::Value;

use crate::legacy::{Component, FieldDef, LegacyProject, ParamDef, RouteDef, StepDef, Validation, VoterCondition};

/// The converted project: `codabra.yml` and the documents to write under `codabra/`, keyed by
/// their path relative to the root.
#[derive(Debug, Default)]
pub struct Converted {
    pub project: ProjectFile,
    pub documents: IndexMap<PathBuf, Document>,
    pub notes: Vec<String>,
}

pub fn convert(legacy: &LegacyProject, root: &Path) -> Converted {
    let mut converter = Converter { legacy, root, out: Converted::default(), model_names: Vec::new() };
    converter.run();
    converter.out
}

struct Converter<'a> {
    legacy: &'a LegacyProject,
    root: &'a Path,
    out: Converted,
    model_names: Vec<String>,
}

/// Where a converted definition goes: `codabra/<section>/<file stem>.yml`.
fn document_path(section: &str, source: &Path) -> PathBuf {
    let stem = source.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_else(|| section.to_string());
    PathBuf::from("codabra").join(section).join(format!("{stem}.yml"))
}

/// A string literal of the expression language.
fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\\', "\\\\").replace('\'', "\\'"))
}

/// `$name` references become names; JavaScript equality becomes `==`.
fn expression(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let mut chars = source.chars().peekable();
    while let Some(character) = chars.next() {
        if character == '$' && chars.peek().is_some_and(|next| next.is_ascii_alphabetic() || *next == '_') {
            continue;
        }
        out.push(character);
    }
    out.replace("!==", "!=").replace("===", "==")
}

/// A value of a step: `$x` reads a variable, anything else is a literal.
fn value(value: &Value) -> Option<Scalar> {
    Some(match value {
        Value::String(text) => match text.strip_prefix('$') {
            Some(name) => Scalar::String(name.to_string()),
            None => Scalar::String(quote(text)),
        },
        Value::Bool(flag) => Scalar::Bool(*flag),
        Value::Number(number) => match number.as_i64() {
            Some(integer) => Scalar::Int(integer),
            None => Scalar::Float(number.as_f64().unwrap_or_default()),
        },
        Value::Null => Scalar::Null(()),
        Value::Array(_) | Value::Object(_) => return None,
    })
}

/// The written type of an old type name.
fn map_type(ty: &str) -> String {
    let (base, list) = match ty.strip_suffix("[]") {
        Some(base) => (base, true),
        None => (ty, false),
    };
    let base = match base {
        "number" => "int",
        "boolean" => "bool",
        "date" | "date_now" => "datetime",
        other => other,
    };
    if list { format!("{base}[]") } else { base.to_string() }
}

fn rule(validation: &Validation) -> Option<RuleSpec> {
    let (name, value, message) = match validation {
        Validation::Name(name) => (name.as_str(), None, None),
        Validation::Rule { rule, value, message } => (rule.as_str(), value.as_ref(), message.clone()),
    };
    let number = value.and_then(Value::as_u64);
    let mut detail = RuleDetail { message, ..Default::default() };
    match name {
        "notEmpty" => detail.not_blank = Some(true),
        "isEmail" => detail.email = Some(true),
        "minLength" => detail.min_length = Some(number?),
        "maxLength" => detail.max_length = Some(number?),
        _ => return None,
    }
    if detail.message.is_some() || detail.min_length.is_some() || detail.max_length.is_some() {
        return Some(RuleSpec::Full(detail));
    }
    Some(RuleSpec::Short(if detail.email.is_some() { "email" } else { "not_blank" }.into()))
}

fn action(method: &str) -> Option<&'static str> {
    Some(match method.to_ascii_uppercase().as_str() {
        "GET" => "read",
        "POST" => "create",
        "PUT" | "PATCH" => "update",
        "DELETE" => "delete",
        _ => return None,
    })
}

impl Converter<'_> {
    fn note(&mut self, note: impl Into<String>) {
        self.out.notes.push(note.into());
    }

    fn document(&mut self, section: &str, source: &Path) -> &mut Document {
        self.out.documents.entry(document_path(section, source)).or_default()
    }

    fn run(&mut self) {
        self.model_names = self.legacy.models.iter().map(|model| model.value.name.clone()).collect();
        self.settings();
        self.models();
        self.lift_route_rules();
        let policies = self.policies();
        self.functions();
        self.events();
        let endpoints = self.endpoints(&policies);
        self.views(&endpoints);
    }

    fn uses_auth(&self) -> bool {
        self.legacy.routes.iter().any(|route| route.value.auth) || !self.legacy.voters.is_empty() || self.has_sign_in_form()
    }

    /// A form that submits nowhere and asks for a password: a sign-in form, which the auth
    /// feature serves with `POST /api/auth/login`.
    fn has_sign_in_form(&self) -> bool {
        fn sign_in(component: &Component) -> bool {
            let mut children = component.fields.iter().chain(&component.children);
            (component.kind == "form" && component.route.is_none() && children.clone().any(|child| child.kind == "password"))
                || children.any(sign_in)
        }
        self.legacy.views.iter().any(|view| sign_in(&view.value.root))
    }

    fn settings(&mut self) {
        let legacy = &self.legacy.settings;
        let mut features = legacy.features.clone();
        if self.uses_auth() && !features.iter().any(|feature| feature == "auth") {
            features.insert(0, "auth".into());
            if self.legacy.routes.iter().any(|route| route.value.auth) || !self.legacy.voters.is_empty() {
                self.note("`auth` was added to `features`: routes require authentication or voters check accounts, which now come from the auth feature (real sessions instead of the user id as bearer token)");
            } else {
                self.note("`auth` was added to `features`: a view has a sign-in form, which now signs in through the auth feature's accounts and sessions");
            }
        }
        let mut targets = IndexMap::new();
        for provider in &legacy.providers {
            let mut key = provider.provider.clone();
            let mut counter = 2;
            while targets.contains_key(&key) {
                key = format!("{}-{counter}", provider.provider);
                counter += 1;
            }
            let database = match provider.database.as_deref() {
                Some("sqlite") => Some(Database::Sqlite),
                Some("postgresql") => Some(Database::Postgresql),
                Some("mysql") => Some(Database::Mysql),
                Some("memory") => {
                    self.out.notes.push(format!("target `{key}`: the in-memory store is gone; data is now kept in SQLite"));
                    Some(Database::Sqlite)
                }
                _ => None,
            };
            let mut options = IndexMap::new();
            if let Some(orm) = provider.orm.as_deref().filter(|orm| *orm != "native") {
                options.insert("orm".to_string(), Value::String(orm.to_string()));
            }
            let output = (provider.provider == "nextjs" && !self.root.join("apps/nextjs").exists() && self.root.join("apps/web").is_dir())
                .then(|| "apps/web".to_string());
            let target = (key != provider.provider).then(|| provider.provider.clone());
            let spec = TargetSpec { target, output, database, port: None, options };
            targets.insert(key, (spec != TargetSpec::default()).then_some(spec));
        }
        if legacy.providers.is_empty() {
            self.note("no provider was configured: add a target to `targets` in codabra.yml");
        }
        self.out.project = ProjectFile { schema: None, version: codabra_config::FORMAT_VERSION, features, targets, ..Default::default() };
    }

    fn models(&mut self) {
        let mut added: Vec<(String, String, String)> = Vec::new();
        for model in &self.legacy.models {
            let name = &model.value.name;
            let mut spec = ModelSpec::default();
            for (field_name, field) in &model.value.fields {
                if field_name == "id" {
                    self.out.notes.push(format!("{name}.id: removed, every model has a UUID `id`"));
                    continue;
                }
                let (converted, backref) = self.field(name, field_name, field);
                if let Some(target) = backref {
                    added.push((target, naming::camel_case(name), name.clone()));
                }
                spec.fields.insert(field_name.clone(), converted);
            }
            self.document("models", &model.file).models.insert(name.clone(), spec);
        }
        // A one-to-many relation is now stored on the "many" side, as in the old generated schema.
        for (target, field, source) in added {
            let Some(model) = self.out.documents.values_mut().find_map(|document| document.models.get_mut(&target)) else { continue };
            if !model.fields.contains_key(&field) {
                model.fields.insert(field.clone(), FieldSpec::Short(source.clone()));
                self.out.notes.push(format!("{target}.{field}: added, the record of {source} it belongs to (one-to-many relation)"));
            }
        }
    }

    /// The converted field, and the model that receives the other side of a one-to-many relation.
    fn field(&mut self, model: &str, name: &str, field: &FieldDef) -> (FieldSpec, Option<String>) {
        let legacy = field.detail();
        let optional = legacy.required == Some(false);
        let mut detail = FieldDetail { unique: legacy.unique, ..Default::default() };
        let mut backref = None;
        let target = legacy.relation.as_ref().map(|relation| relation.model.clone()).unwrap_or_else(|| legacy.ty.clone());
        let is_model = self.model_names.contains(&target);
        let ty = match legacy.relation.as_ref().map(|relation| relation.kind.as_str()) {
            Some("one-to-many") if is_model => {
                detail.via = Some(naming::camel_case(model));
                backref = Some(target.clone());
                format!("{target}[]")
            }
            Some("many-to-many") if is_model => format!("{target}[]"),
            Some("one-to-one") if is_model => {
                detail.unique = true;
                self.out.notes.push(format!("{model}.{name}: the one-to-one relation is now stored on {model}, as the id of a {target}"));
                format!("{target}?")
            }
            _ if legacy.ty == "date_now" => {
                detail.default = Some(Scalar::String("now".into()));
                detail.readonly = true;
                "datetime".into()
            }
            _ => {
                if !is_model && !["string", "number", "boolean", "date", "uuid"].contains(&legacy.ty.as_str()) {
                    self.out.notes.push(format!("{model}.{name}: unknown type `{}` kept as written", legacy.ty));
                }
                map_type(&legacy.ty)
            }
        };
        if let Some(default) = &legacy.default {
            detail.default = value(default).map(|scalar| match scalar {
                // Defaults are values, not expressions.
                Scalar::String(_) => Scalar::String(default.as_str().unwrap_or_default().to_string()),
                other => other,
            });
        }
        let ty = if optional && !ty.ends_with('?') && !ty.ends_with("[]") { format!("{ty}?") } else { ty };
        detail.ty = Some(ty);
        (field_spec(detail), backref)
    }

    /// Validations of create and update bodies become rules of the model fields.
    fn lift_route_rules(&mut self) {
        for route in &self.legacy.routes {
            let route = &route.value;
            if route.function.is_some() || !matches!(route.method.to_ascii_uppercase().as_str(), "POST" | "PUT" | "PATCH") {
                continue;
            }
            let Some(model_name) = response_model(route) else { continue };
            for (field_name, param) in &route.body {
                let rules: Vec<RuleSpec> = param.validation().iter().filter_map(rule).collect();
                let unknown = param.validation().len() - rules.len();
                let Some(spec) = self.out.documents.values_mut().find_map(|document| document.models.get_mut(&model_name)) else {
                    continue;
                };
                let Some(field) = spec.fields.get_mut(field_name) else {
                    self.out.notes.push(format!(
                        "{} {}: the body field `{field_name}` is not a field of {model_name}; it is dropped",
                        route.method, route.path
                    ));
                    continue;
                };
                if unknown > 0 {
                    self.out.notes.push(format!(
                        "{} {}: some validations of `{field_name}` have no equivalent and were dropped",
                        route.method, route.path
                    ));
                }
                if rules.is_empty() {
                    continue;
                }
                let mut detail = match field {
                    FieldSpec::Short(ty) => FieldDetail { ty: Some(ty.clone()), ..Default::default() },
                    FieldSpec::Full(detail) => detail.clone(),
                };
                for rule in rules {
                    if !detail.rules.contains(&rule) {
                        detail.rules.push(rule);
                    }
                }
                *field = field_spec(detail);
            }
        }
    }

    /// Voters become policies, one per voter and model. Returns (voter, model) → policy.
    fn policies(&mut self) -> IndexMap<(String, String), String> {
        let mut names = IndexMap::new();
        for voter in &self.legacy.voters {
            let mut by_model: IndexMap<String, Vec<PolicyRuleSpec>> = IndexMap::new();
            for rule in &voter.value.rules {
                let mut actions: Vec<String> = Vec::new();
                for method in &rule.methods {
                    if let Some(action) = action(method)
                        && !actions.iter().any(|existing| existing == action)
                    {
                        actions.push(action.into());
                    }
                }
                let condition = rule.condition.as_ref().and_then(|condition| self.voter_condition(&rule.resource, condition));
                let rules = by_model.entry(rule.resource.clone()).or_default();
                // A rule about `resource` cannot allow `create`: the record does not exist yet.
                if condition.is_some() && actions.iter().any(|action| action == "create") {
                    actions.retain(|action| action != "create");
                    rules
                        .push(PolicyRuleSpec { allow: OneOrMany::One("create".into()), when: Some(Scalar::String("user != null".into())) });
                    self.out.notes.push(format!(
                        "policy for {}: `create` now requires a signed-in account; the condition on the resource applies to the other actions",
                        rule.resource
                    ));
                }
                if actions.is_empty() {
                    continue;
                }
                let allow = if actions.len() == 1 { OneOrMany::One(actions.remove(0)) } else { OneOrMany::Many(actions) };
                rules.push(PolicyRuleSpec { allow, when: condition.map(Scalar::String) });
            }
            let single = by_model.len() == 1;
            for (model, rules) in by_model {
                let name = if single { voter.value.name.clone() } else { format!("{}{model}", voter.value.name) };
                names.insert((voter.value.name.clone(), model.clone()), name.clone());
                self.document("policies", &voter.file).policies.insert(name, PolicySpec { model, rules });
            }
        }
        names
    }

    fn voter_condition(&mut self, model: &str, condition: &VoterCondition) -> Option<String> {
        if condition.own {
            // `self` compared the `userId` of the record with the account id.
            if let Some(field) = self
                .out
                .documents
                .values_mut()
                .find_map(|document| document.models.get_mut(model))
                .and_then(|spec| spec.fields.get_mut("userId"))
            {
                let detail = match field {
                    FieldSpec::Short(ty) => FieldDetail { ty: Some(ty.clone()), ..Default::default() },
                    FieldSpec::Full(detail) => detail.clone(),
                };
                if detail.ty.as_deref().is_some_and(|ty| ty.trim_end_matches('?') == "string") {
                    let optional = detail.ty.as_deref().is_some_and(|ty| ty.ends_with('?'));
                    *field = field_spec(FieldDetail { ty: Some(if optional { "uuid?" } else { "uuid" }.into()), ..detail });
                    self.out.notes.push(format!("{model}.userId: now a uuid, the type of account ids"));
                }
            } else {
                self.out.notes.push(format!("a voter checks the owner of {model} records, but {model} has no `userId` field"));
            }
            return Some("resource.userId == user.id".into());
        }
        let field = condition.field.as_deref()?;
        let operator = match condition.operator.as_deref()? {
            "===" => "==",
            "!==" => "!=",
            other => other,
        };
        let literal = match condition.value.as_ref().and_then(value) {
            Some(Scalar::String(text)) => text,
            Some(other) => other.to_source(),
            None => "null".into(),
        };
        Some(format!("resource.{field} {operator} {literal}"))
    }

    fn functions(&mut self) {
        // First the return types, so that a call knows whether it has a result.
        let mut returns = IndexMap::new();
        for function in &self.legacy.functions {
            let params = param_types(&function.value.params);
            returns.insert(function.value.name.clone(), infer_returns(&function.value.steps, &params, &mut None));
        }
        for function in &self.legacy.functions {
            let legacy = &function.value;
            let params = param_types(&legacy.params);
            let mut spec = FunctionSpec {
                params: legacy.params.iter().map(|(name, param)| (name.clone(), param_spec(param))).collect(),
                returns: returns.get(&legacy.name).cloned().flatten(),
                ..Default::default()
            };
            spec.steps = self.steps(&legacy.name, &legacy.steps, &params, &returns);
            if spec.steps.is_empty() {
                self.out.notes.push(format!("function {}: it has no steps; add some or remove it", legacy.name));
            }
            if spec.returns.is_none() && has_valued_return(&legacy.steps) {
                self.out.notes.push(format!("function {}: its return type could not be inferred; add `returns`", legacy.name));
            }
            self.document("functions", &function.file).functions.insert(legacy.name.clone(), spec);
        }
    }

    fn steps(
        &mut self,
        function: &str,
        steps: &[StepDef],
        params: &IndexMap<String, String>,
        returns: &IndexMap<String, Option<String>>,
    ) -> Vec<StepSpec> {
        let mut out = Vec::new();
        for step in steps {
            let model = step.model.clone().unwrap_or_default();
            let data = |this: &mut Self, map: &Option<IndexMap<String, Value>>| -> Option<IndexMap<String, Scalar>> {
                map.as_ref().map(|map| {
                    map.iter()
                        .filter_map(|(key, raw)| match value(raw) {
                            Some(scalar) => Some((key.clone(), scalar)),
                            None => {
                                this.out.notes.push(format!("function {function}: the value of `{key}` is an object or a list, which steps do not support; it is dropped"));
                                None
                            }
                        })
                        .collect()
                })
            };
            match step.kind.as_str() {
                "create" => out.push(StepSpec {
                    create: Some(model),
                    data: data(self, &step.data),
                    as_: Some("result".into()),
                    ..Default::default()
                }),
                "query" => out.push(StepSpec {
                    list: Some(model),
                    where_: data(self, &step.filter).filter(|map| !map.is_empty()),
                    as_: Some("result".into()),
                    ..Default::default()
                }),
                "update" | "delete" => {
                    let filter = data(self, &step.filter).unwrap_or_default();
                    let id = match filter.get("id") {
                        Some(id) if filter.len() == 1 => id.clone(),
                        _ => {
                            // Find the record first: writes now target one record by id.
                            out.push(StepSpec {
                                find: Some(model.clone()),
                                where_: Some(filter),
                                as_: Some("target".into()),
                                ..Default::default()
                            });
                            out.push(StepSpec {
                                if_: Some(Scalar::String("target == null".into())),
                                then: Some(vec![StepSpec {
                                    fail: Some(FailSpec::Full(FailDetail {
                                        status: Some(404),
                                        code: None,
                                        message: format!("{model} not found"),
                                    })),
                                    ..Default::default()
                                }]),
                                ..Default::default()
                            });
                            Scalar::String("target.id".into())
                        }
                    };
                    if step.kind == "update" {
                        out.push(StepSpec {
                            update: Some(model),
                            id: Some(id),
                            data: data(self, &step.data),
                            as_: Some("result".into()),
                            ..Default::default()
                        });
                    } else {
                        out.push(StepSpec { delete: Some(model), id: Some(id), ..Default::default() });
                    }
                }
                "condition" => {
                    let condition = step.condition.as_deref().map(expression).unwrap_or_else(|| "true".into());
                    let then = self.steps(function, &step.then, params, returns);
                    let otherwise = self.steps(function, &step.otherwise, params, returns);
                    out.push(StepSpec {
                        if_: Some(Scalar::String(condition)),
                        then: Some(then),
                        else_: (!otherwise.is_empty()).then_some(otherwise),
                        ..Default::default()
                    });
                }
                "return" => {
                    let returned = match &step.value {
                        Some(raw) => match value(raw) {
                            Some(scalar) => Some(scalar),
                            None => {
                                self.out.notes.push(format!(
                                    "function {function}: returning an object or a list is not supported; the step returns null"
                                ));
                                Some(Scalar::Null(()))
                            }
                        },
                        None => None,
                    };
                    out.push(StepSpec { return_: Some(returned), ..Default::default() });
                }
                "call" => {
                    let callee = step.function.clone().unwrap_or_default();
                    let callee_params: Vec<String> = self
                        .legacy
                        .functions
                        .iter()
                        .find(|function| function.value.name == callee)
                        .map(|function| function.value.params.keys().cloned().collect())
                        .unwrap_or_default();
                    // The old runtime passed every parameter of the caller.
                    let args: IndexMap<String, Scalar> = callee_params
                        .iter()
                        .filter(|name| params.contains_key(*name))
                        .map(|name| (name.clone(), Scalar::String(name.clone())))
                        .collect();
                    let has_result = returns.get(&callee).is_some_and(Option::is_some);
                    out.push(StepSpec {
                        call: Some(callee),
                        args: (!args.is_empty()).then_some(args),
                        as_: has_result.then(|| "result".into()),
                        ..Default::default()
                    });
                }
                other => self.out.notes.push(format!("function {function}: unknown step type `{other}` dropped")),
            }
        }
        out
    }

    /// Events: `onUserCreated` becomes `User.created`. A function that does not take the record
    /// is called through a small handler that does.
    fn events(&mut self) {
        for event in &self.legacy.events {
            let legacy = &event.value;
            let Some((model, action)) = parse_trigger(&legacy.trigger) else {
                self.out.notes.push(format!(
                    "event `{}`: the trigger `{}` is not on<Model>Created|Updated|Deleted; it is dropped",
                    legacy.name.as_deref().unwrap_or_default(),
                    legacy.trigger
                ));
                continue;
            };
            let Some(model) = self.model_names.iter().find(|name| name.eq_ignore_ascii_case(&model)).cloned() else {
                self.out.notes.push(format!("event `{}`: no model named {model}; it is dropped", legacy.trigger));
                continue;
            };
            let key = format!("{model}.{}", action.to_ascii_lowercase());
            let function = self.legacy.functions.iter().find(|function| function.value.name == legacy.function);
            let takes_record = function.is_some_and(|function| {
                let mut params = function.value.params.values();
                matches!((params.next(), params.next()), (Some(param), None) if param.ty() == model && param.required())
            });
            let handler = if takes_record || function.is_none() {
                legacy.function.clone()
            } else {
                let handler = format!("On{model}{action}");
                let fields: Vec<String> = self
                    .out
                    .documents
                    .values()
                    .find_map(|document| document.models.get(&model))
                    .map(|spec| spec.fields.keys().cloned().chain(["id".to_string()]).collect())
                    .unwrap_or_default();
                let args: IndexMap<String, Scalar> = function
                    .map(|function| {
                        function
                            .value
                            .params
                            .keys()
                            .filter(|name| fields.contains(name))
                            .map(|name| (name.clone(), Scalar::String(format!("record.{name}"))))
                            .collect()
                    })
                    .unwrap_or_default();
                let spec = FunctionSpec {
                    params: IndexMap::from([("record".to_string(), ParamSpec::Short(model.clone()))]),
                    description: Some(format!("Calls {} when a {model} is {}.", legacy.function, action.to_ascii_lowercase())),
                    steps: vec![StepSpec {
                        call: Some(legacy.function.clone()),
                        args: (!args.is_empty()).then_some(args),
                        ..Default::default()
                    }],
                    ..Default::default()
                };
                self.document("events", &event.file).functions.insert(handler.clone(), spec);
                self.out.notes.push(format!("{key}: {handler} passes the fields of the record to {}", legacy.function));
                handler
            };
            let entry = self.document("events", &event.file).events.entry(key).or_insert_with(|| OneOrMany::Many(Vec::new()));
            let mut handlers = entry.to_vec();
            handlers.push(handler);
            *entry = if handlers.len() == 1 { OneOrMany::One(handlers.remove(0)) } else { OneOrMany::Many(handlers) };
        }
    }

    /// Routes become endpoints. Returns the converted endpoints as (method, path) pairs.
    fn endpoints(&mut self, policies: &IndexMap<(String, String), String>) -> Vec<(String, String)> {
        let mut keys: Vec<(String, String)> = Vec::new();
        for route in &self.legacy.routes {
            let legacy = &route.value;
            let method = legacy.method.to_ascii_uppercase();
            let label = format!("{method} {}", legacy.path);
            if keys.iter().any(|(other_method, path)| *other_method == method && *path == legacy.path) {
                self.out.notes.push(format!("{label}: defined twice; the second definition is dropped"));
                continue;
            }
            let mut detail = EndpointDetail { auth: legacy.auth, ..Default::default() };
            let model = response_model(legacy).filter(|model| self.model_names.contains(model));
            let dynamic = legacy.path.contains("/:");
            let crud = if let Some(location) = &legacy.redirect {
                detail.redirect = Some(location.clone());
                None
            } else if let Some(function) = &legacy.function {
                detail.run = Some(function.clone());
                None
            } else {
                let model = match (method.as_str(), model) {
                    ("DELETE", None) => {
                        let sibling = self
                            .legacy
                            .routes
                            .iter()
                            .filter(|other| other.value.path == legacy.path)
                            .find_map(|other| response_model(&other.value));
                        if let Some(model) = &sibling {
                            self.out.notes.push(format!("{label}: now deletes the {model} record (the model of the other routes on this path); it used to do nothing"));
                        }
                        sibling
                    }
                    (_, model) => model,
                };
                let Some(model) = model else {
                    self.out.notes.push(format!("{label}: no model, function or redirect, so it did nothing; it is dropped"));
                    continue;
                };
                let slot = match method.as_str() {
                    "GET" if dynamic && !legacy.response.as_deref().unwrap_or_default().ends_with("[]") => &mut detail.get,
                    "GET" => &mut detail.list,
                    "POST" => &mut detail.create,
                    "PUT" | "PATCH" => &mut detail.update,
                    "DELETE" => &mut detail.delete,
                    _ => {
                        self.out.notes.push(format!("{label}: unknown method; it is dropped"));
                        continue;
                    }
                };
                *slot = Some(model.clone());
                Some(model)
            };
            if let Some(voter) = &legacy.voter {
                match crud.as_ref().and_then(|model| policies.get(&(voter.clone(), model.clone()))) {
                    Some(policy) => detail.policy = Some(policy.clone()),
                    None => self.out.notes.push(format!("{label}: the voter {voter} does not apply here (it has no rule for this model, or the route calls a function); it is dropped")),
                }
            }
            keys.push((method.clone(), legacy.path.clone()));
            let spec = short_form(&detail).map_or_else(|| EndpointSpec::Full(Box::new(detail)), EndpointSpec::Short);
            self.document("endpoints", &route.file).endpoints.insert(label, spec);
        }
        keys
    }

    fn views(&mut self, endpoints: &[(String, String)]) {
        let features = self.out.project.features.clone();
        for view in &self.legacy.views {
            let legacy = &view.value;
            let root = self.component(&legacy.name, &legacy.root, endpoints, &features);
            let spec = ViewSpec { path: legacy.path.clone(), title: None, root };
            self.document("views", &view.file).views.insert(legacy.name.clone(), spec);
        }
    }

    fn component(&mut self, view: &str, legacy: &Component, endpoints: &[(String, String)], features: &[String]) -> ComponentSpec {
        let input = matches!(legacy.kind.as_str(), "input" | "email" | "password" | "select");
        let children: Vec<ComponentSpec> =
            legacy.fields.iter().chain(&legacy.children).map(|child| self.component(view, child, endpoints, features)).collect();
        let endpoint = match &legacy.route {
            Some(route) if route.contains(' ') => Some(route.clone()),
            Some(route) => {
                let wanted: &[&str] = if legacy.kind == "form" { &["POST", "PUT", "PATCH", "DELETE"] } else { &["GET"] };
                let found =
                    wanted.iter().find_map(|method| endpoints.iter().find(|(other_method, path)| other_method == method && path == route));
                match found {
                    Some((method, path)) => Some(format!("{method} {path}")),
                    None => {
                        self.out.notes.push(format!("view {view}: no endpoint matches the route `{route}`"));
                        None
                    }
                }
            }
            None if legacy.kind == "form" => {
                let has_password = children.iter().any(|child| child.kind == "password");
                if has_password && features.iter().any(|feature| feature == "auth") {
                    self.out.notes.push(format!("view {view}: the form now signs in through POST /api/auth/login"));
                    Some("POST /api/auth/login".into())
                } else {
                    self.out.notes.push(format!("view {view}: a form now submits to an endpoint; set its `endpoint`"));
                    None
                }
            }
            None => None,
        };
        ComponentSpec {
            kind: legacy.kind.clone(),
            id: if input { None } else { legacy.id.clone() },
            label: legacy.label.clone(),
            model: legacy.model.clone(),
            endpoint,
            field: if input { legacy.id.clone() } else { None },
            children,
            props: legacy.props.clone(),
        }
    }
}

/// The short form `string?` when the field has nothing but a type.
fn field_spec(detail: FieldDetail) -> FieldSpec {
    match &detail.ty {
        Some(ty) if detail == (FieldDetail { ty: Some(ty.clone()), ..Default::default() }) => FieldSpec::Short(ty.clone()),
        _ => FieldSpec::Full(detail),
    }
}

/// `list User` when the endpoint has no option.
fn short_form(detail: &EndpointDetail) -> Option<String> {
    if detail.auth || detail.policy.is_some() || detail.status.is_some() || !detail.params.is_empty() || !detail.query.is_empty() {
        return None;
    }
    let actions = [
        ("list", &detail.list),
        ("get", &detail.get),
        ("create", &detail.create),
        ("update", &detail.update),
        ("delete", &detail.delete),
        ("run", &detail.run),
        ("redirect", &detail.redirect),
    ];
    actions.iter().find_map(|(action, argument)| argument.as_ref().map(|argument| format!("{action} {argument}")))
}

fn response_model(route: &RouteDef) -> Option<String> {
    let response = route.response.as_deref()?.trim();
    let model = response.strip_suffix("[]").unwrap_or(response).trim();
    (!model.is_empty()).then(|| model.to_string())
}

/// `onUserCreated` → (`User`, `Created`).
fn parse_trigger(trigger: &str) -> Option<(String, String)> {
    let body = trigger.strip_prefix("on")?;
    ["Created", "Updated", "Deleted"].iter().find_map(|action| {
        let model = body.strip_suffix(action)?;
        (!model.is_empty()).then(|| (model.to_string(), (*action).to_string()))
    })
}

fn param_spec(param: &ParamDef) -> ParamSpec {
    let ty = map_type(param.ty());
    if param.required() { ParamSpec::Short(ty) } else { ParamSpec::Full(ParamDetail { ty, optional: Some(true), ..Default::default() }) }
}

fn param_types(params: &IndexMap<String, ParamDef>) -> IndexMap<String, String> {
    params.iter().map(|(name, param)| (name.clone(), map_type(param.ty()))).collect()
}

/// The type of the first `return` that gives a value, following the type of `result`.
fn infer_returns(steps: &[StepDef], params: &IndexMap<String, String>, result: &mut Option<String>) -> Option<String> {
    for step in steps {
        let model = step.model.clone().unwrap_or_default();
        match step.kind.as_str() {
            "create" | "update" => *result = Some(model),
            "query" => *result = Some(format!("{model}[]")),
            "condition" => {
                let mut branch = result.clone();
                if let Some(found) =
                    infer_returns(&step.then, params, &mut branch).or_else(|| infer_returns(&step.otherwise, params, &mut result.clone()))
                {
                    return Some(found);
                }
            }
            "return" => {
                let found = match step.value.as_ref()? {
                    Value::String(text) if text == "$result" => result.clone(),
                    Value::String(text) if text.starts_with('$') => params.get(&text[1..]).cloned(),
                    Value::String(_) => Some("string".into()),
                    Value::Bool(_) => Some("bool".into()),
                    Value::Number(number) if number.is_i64() => Some("int".into()),
                    Value::Number(_) => Some("float".into()),
                    _ => None,
                };
                if found.is_some() {
                    return found;
                }
            }
            _ => {}
        }
    }
    None
}

fn has_valued_return(steps: &[StepDef]) -> bool {
    steps.iter().any(|step| {
        (step.kind == "return" && step.value.as_ref().is_some_and(|value| !value.is_null()))
            || has_valued_return(&step.then)
            || has_valued_return(&step.otherwise)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_expressions() {
        assert_eq!(expression("$total > 10 && $result !== null"), "total > 10 && result != null");
        assert_eq!(expression("$a === 'x'"), "a == 'x'");
        assert_eq!(quote("it's"), "'it\\'s'");
        assert_eq!(value(&Value::String("$email".into())), Some(Scalar::String("email".into())));
        assert_eq!(value(&Value::String("hello".into())), Some(Scalar::String("'hello'".into())));
        assert_eq!(map_type("number[]"), "int[]");
        assert_eq!(parse_trigger("onUserCreated"), Some(("User".into(), "Created".into())));
        assert_eq!(parse_trigger("onCreated"), None);
    }
}
