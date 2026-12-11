//! Functions and their steps.

use codabra_config::{FailSpec, ParamSpec, Scalar, StepSpec};
use codabra_ir::api::Param;
use codabra_ir::{Assignment, BinaryOp, Expr, ExprKind, Function, Literal, Model, Order, Step, Type, http};
use indexmap::IndexMap;

use super::Compiler;
use crate::diagnostic::At;
use crate::expr::Scope;
use crate::suggest::did_you_mean;

/// What the steps of one function may do.
struct Context {
    returns: Option<Type>,
    params: Vec<String>,
}

const VERBS: [&str; 10] = ["let", "find", "list", "create", "update", "delete", "if", "call", "fail", "return"];

impl Compiler<'_> {
    /// Parameters and return types first, so that functions can call each other in any order.
    pub(super) fn compile_function_signatures(&mut self) {
        for (name, item) in &self.collected.functions {
            let at = At::new(&item.file, "functions").key(name);
            if !self.check_type_name(name, "function", &at) {
                continue;
            }
            let params = self.compile_params(&item.value.params, &at.key("params"), false);
            let returns = match &item.value.returns {
                Some(written) => match self.resolve_type(written, &at.key("returns")) {
                    Some(resolved) if resolved.ty == Type::Password => {
                        self.sink.error(&at.key("returns"), "a password cannot be returned");
                        None
                    }
                    Some(resolved) => Some(resolved.to_type()),
                    None => None,
                },
                None => None,
            };
            self.functions.push(Function {
                name: name.clone(),
                params,
                returns,
                steps: Vec::new(),
                description: item.value.description.clone(),
            });
        }
    }

    /// Parameters of a function or query parameters of an endpoint.
    pub(super) fn compile_params(&mut self, specs: &IndexMap<String, ParamSpec>, at: &At, request: bool) -> Vec<Param> {
        let mut params = Vec::new();
        for (name, spec) in specs {
            let at = at.key(name);
            if !self.check_variable_name(name, "parameter", &at) {
                continue;
            }
            let (written, optional, rules) = match spec {
                ParamSpec::Short(written) => (written.clone(), None, Vec::new()),
                ParamSpec::Full(detail) => (detail.ty.clone(), detail.optional, detail.rules.clone()),
            };
            let Some(resolved) = self.resolve_type(&written, &at) else { continue };
            if resolved.ty == Type::Password {
                self.sink.error(&at, "use `string` for a parameter that carries a password");
                continue;
            }
            if request && (resolved.list || matches!(resolved.ty, Type::Model(_) | Type::Json)) {
                self.sink.error(&at, format!("a query parameter cannot be a {}", resolved.to_type()));
                continue;
            }
            let rules = self.compile_rules(&rules, &resolved.ty, &at.key("rules"));
            let ty = if resolved.list { Type::list(resolved.ty.clone()) } else { resolved.ty.clone() };
            params.push(Param { name: name.clone(), ty, optional: resolved.optional || optional.unwrap_or(request), rules });
        }
        params
    }

    pub(super) fn compile_function_bodies(&mut self) {
        for (name, item) in &self.collected.functions {
            let Some(signature) = self.functions.iter().find(|function| function.name == *name).cloned() else { continue };
            let at = At::new(&item.file, "functions").key(name);
            let mut scope = self.base_scope();
            for param in &signature.params {
                scope.define(&param.name, param_type(param));
            }
            let context =
                Context { returns: signature.returns.clone(), params: signature.params.iter().map(|param| param.name.clone()).collect() };
            let steps_at = at.key("steps");
            if item.value.steps.is_empty() {
                self.sink.error(&steps_at, "a function needs at least one step");
            }
            let errors = self.sink.error_count();
            let steps = self.compile_steps(&item.value.steps, &mut scope, &context, &steps_at);
            if let Some(returns) = &signature.returns
                && !item.value.steps.is_empty()
                && self.sink.error_count() == errors
                && !terminates(&steps)
            {
                self.sink.error(&steps_at, format!("the function returns {returns}, but can reach its end without a `return` or a `fail`"));
            }
            if let Some(function) = self.functions.iter_mut().find(|function| function.name == *name) {
                function.steps = steps;
            }
        }
    }

    fn compile_steps(&mut self, specs: &[StepSpec], scope: &mut Scope, context: &Context, at: &At) -> Vec<Step> {
        let mut steps = Vec::new();
        let mut warned = false;
        for (index, spec) in specs.iter().enumerate() {
            let at = at.index(index);
            if !warned && steps.last().is_some_and(|step| matches!(step, Step::Return { .. } | Step::Fail { .. })) {
                self.sink.warning(&at, "this step is never reached: the step before it ends the function");
                warned = true;
            }
            if let Some(step) = self.compile_step(spec, scope, context, &at) {
                // After `if: x == null` whose steps end the function, `x` is not null.
                if let Step::If { condition, then, otherwise } = &step
                    && otherwise.is_empty()
                    && terminates(then)
                    && let Some(name) = null_check(condition, BinaryOp::Eq)
                {
                    narrow(scope, name);
                }
                steps.push(step);
            }
        }
        steps
    }

    fn compile_step(&mut self, spec: &StepSpec, scope: &mut Scope, context: &Context, at: &At) -> Option<Step> {
        let present = [
            spec.let_.is_some(),
            spec.find.is_some(),
            spec.list.is_some(),
            spec.create.is_some(),
            spec.update.is_some(),
            spec.delete.is_some(),
            spec.if_.is_some(),
            spec.call.is_some(),
            spec.fail.is_some(),
            spec.return_.is_some(),
        ];
        let verbs: Vec<&str> = VERBS.iter().zip(present).filter_map(|(verb, set)| set.then_some(*verb)).collect();
        let verb = match verbs.as_slice() {
            [verb] => *verb,
            [] => {
                self.sink.error(at, format!("a step needs one of: {}", VERBS.join(", ")));
                return None;
            }
            many => {
                self.sink.error(at, format!("a step does one thing, and this one has {}: split it", many.join(", ")));
                return None;
            }
        };
        let allowed: &[&str] = match verb {
            "find" => &["where", "as"],
            "list" => &["where", "as", "order_by", "limit"],
            "create" => &["data", "as"],
            "update" => &["id", "data", "as"],
            "delete" => &["id"],
            "if" => &["then", "else"],
            "call" => &["args", "as"],
            _ => &[],
        };
        let modifiers = [
            ("where", spec.where_.is_some()),
            ("data", spec.data.is_some()),
            ("id", spec.id.is_some()),
            ("args", spec.args.is_some()),
            ("as", spec.as_.is_some()),
            ("order_by", spec.order_by.is_some()),
            ("limit", spec.limit.is_some()),
            ("then", spec.then.is_some()),
            ("else", spec.else_.is_some()),
        ];
        for (modifier, set) in modifiers {
            if set && !allowed.contains(&modifier) {
                self.sink.error(&at.key(modifier), format!("`{modifier}` does not apply to a `{verb}` step"));
            }
        }

        match verb {
            "let" => {
                let bindings = spec.let_.as_ref()?;
                if bindings.len() != 1 {
                    self.sink.error(&at.key("let"), "bind one name per `let` step");
                    return None;
                }
                let (name, source) = bindings.first()?;
                let value = self.expression(source, scope, &at.key("let").key(name))?;
                if value.ty == Type::Null {
                    self.sink.error(&at.key("let").key(name), "`null` alone has no type");
                    return None;
                }
                self.bind(name, value.ty.clone(), scope, context, &at.key("let").key(name))?;
                Some(Step::Let { name: name.clone(), value })
            }
            "find" | "list" => {
                let model_name = if verb == "find" { spec.find.as_ref()? } else { spec.list.as_ref()? };
                if !self.require_model(model_name, &at.key(verb)) {
                    return None;
                }
                let model = self.model(model_name)?.clone();
                let filter = self.assignments(&model, spec.where_.as_ref(), scope, &at.key("where"), false);
                let order =
                    spec.order_by.as_ref().map(|order| self.order(&model, &order.to_vec(), &at.key("order_by"))).unwrap_or_default();
                let limit = spec.limit.as_ref().and_then(|limit| self.expression_of(limit, &Type::Int, scope, &at.key("limit")));
                let Some(name) = &spec.as_ else {
                    self.sink.error(at, format!("name the result with `as`: `{verb}: {model_name}` alone has no effect"));
                    return None;
                };
                let ty = if verb == "find" {
                    Type::optional(Type::Model(model.name.clone()))
                } else {
                    Type::list(Type::Model(model.name.clone()))
                };
                self.bind(name, ty, scope, context, &at.key("as"))?;
                Some(if verb == "find" {
                    Step::Find { name: name.clone(), model: model.name, filter }
                } else {
                    Step::List { name: name.clone(), model: model.name, filter, order, limit }
                })
            }
            "create" | "update" => {
                let model_name = if verb == "create" { spec.create.as_ref()? } else { spec.update.as_ref()? };
                if !self.require_model(model_name, &at.key(verb)) {
                    return None;
                }
                let model = self.model(model_name)?.clone();
                if spec.data.as_ref().is_none_or(IndexMap::is_empty) && verb == "update" {
                    self.sink.error(&at.key("data"), "an update needs `data`");
                }
                let data = self.assignments(&model, spec.data.as_ref(), scope, &at.key("data"), true);
                let id = if verb == "update" {
                    match &spec.id {
                        Some(id) => Some(self.expression_of(id, &Type::Uuid, scope, &at.key("id"))?),
                        None => {
                            self.sink.error(at, "an update needs the `id` of the record");
                            return None;
                        }
                    }
                } else {
                    let missing: Vec<&str> = model
                        .fields
                        .iter()
                        .filter(|field| field.required_on_create() && !data.iter().any(|assignment| assignment.field == field.name))
                        .map(|field| field.name.as_str())
                        .collect();
                    if !missing.is_empty() {
                        self.sink.error(
                            &at.key("data"),
                            format!(
                                "{} requires {}",
                                model.name,
                                missing.iter().map(|name| format!("`{name}`")).collect::<Vec<_>>().join(", ")
                            ),
                        );
                    }
                    None
                };
                let name = match &spec.as_ {
                    Some(name) => {
                        self.bind(name, Type::Model(model.name.clone()), scope, context, &at.key("as"))?;
                        Some(name.clone())
                    }
                    None => None,
                };
                Some(match id {
                    Some(id) => Step::Update { name, model: model.name, id, data },
                    None => Step::Create { name, model: model.name, data },
                })
            }
            "delete" => {
                let model_name = spec.delete.as_ref()?;
                if !self.require_model(model_name, &at.key("delete")) {
                    return None;
                }
                let Some(id) = &spec.id else {
                    self.sink.error(at, "a delete needs the `id` of the record");
                    return None;
                };
                let id = self.expression_of(id, &Type::Uuid, scope, &at.key("id"))?;
                Some(Step::Delete { model: model_name.clone(), id })
            }
            "if" => {
                let condition = self.expression_of(spec.if_.as_ref()?, &Type::Bool, scope, &at.key("if"));
                let Some(then_specs) = spec.then.as_ref().filter(|steps| !steps.is_empty()) else {
                    self.sink.error(at, "an `if` needs `then` steps");
                    return None;
                };
                scope.push();
                // Inside `if: x != null`, `x` is not null.
                if let Some(name) = condition.as_ref().and_then(|condition| null_check(condition, BinaryOp::Ne)) {
                    narrow(scope, name);
                }
                let then = self.compile_steps(then_specs, scope, context, &at.key("then"));
                scope.pop();
                scope.push();
                let otherwise = self.compile_steps(spec.else_.as_deref().unwrap_or_default(), scope, context, &at.key("else"));
                scope.pop();
                Some(Step::If { condition: condition?, then, otherwise })
            }
            "call" => {
                let function_name = spec.call.as_ref()?;
                let Some(callee) = self.functions.iter().find(|function| function.name == *function_name).cloned() else {
                    let help = did_you_mean(function_name, self.functions.iter().map(|function| function.name.as_str()));
                    self.sink.error_help(&at.key("call"), format!("unknown function `{function_name}`"), help);
                    return None;
                };
                let args = self.arguments(&callee, spec.args.as_ref(), scope, &at.key("args"));
                let name = match &spec.as_ {
                    Some(name) => {
                        let Some(returns) = callee.returns.clone() else {
                            self.sink.error(&at.key("as"), format!("{function_name} returns nothing"));
                            return None;
                        };
                        self.bind(name, returns, scope, context, &at.key("as"))?;
                        Some(name.clone())
                    }
                    None => None,
                };
                Some(Step::Call { name, function: callee.name, args })
            }
            "fail" => {
                let (status, code, message) = match spec.fail.as_ref()? {
                    FailSpec::Short(message) => (400, None, message.clone()),
                    FailSpec::Full(detail) => (detail.status.unwrap_or(400), detail.code.clone(), detail.message.clone()),
                };
                if !(400..=599).contains(&status) {
                    self.sink.error(&at.key("fail").key("status"), format!("an error status is between 400 and 599, not {status}"));
                }
                if let Some(code) = &code {
                    let snake = code.chars().next().is_some_and(|first| first.is_ascii_lowercase())
                        && code.chars().all(|character| character.is_ascii_lowercase() || character.is_ascii_digit() || character == '_');
                    if !snake {
                        self.sink.error(&at.key("fail").key("code"), format!("codes are snake_case: `{code}`"));
                    }
                }
                if message.trim().is_empty() {
                    self.sink.error(&at.key("fail"), "the message is empty");
                }
                let code = code.unwrap_or_else(|| http::code_for_status(status).to_string());
                Some(Step::Fail { status, code, message })
            }
            "return" => {
                let value = spec.return_.as_ref()?;
                match (&context.returns, value) {
                    (Some(returns), Some(source)) => {
                        let value = self.expression_of(source, returns, scope, &at.key("return"))?;
                        Some(Step::Return { value: Some(value) })
                    }
                    (Some(returns), None) if returns.is_optional() => {
                        Some(Step::Return { value: Some(Expr::new(ExprKind::Literal(Literal::Null), Type::Null)) })
                    }
                    (Some(returns), None) => {
                        self.sink.error(&at.key("return"), format!("the function returns {returns}: give a value"));
                        None
                    }
                    (None, None) => Some(Step::Return { value: None }),
                    (None, Some(_)) => {
                        self.sink.error(&at.key("return"), "the function declares no `returns`: add one, or write `return: null`");
                        None
                    }
                }
            }
            _ => None,
        }
    }

    fn bind(&mut self, name: &str, ty: Type, scope: &mut Scope, context: &Context, at: &At) -> Option<()> {
        if !self.check_variable_name(name, "variable", at) {
            return None;
        }
        if context.params.iter().any(|param| param == name) {
            self.sink.error(at, format!("`{name}` is a parameter of the function: choose another name"));
            return None;
        }
        scope.define(name, ty);
        Some(())
    }

    /// `field: value` pairs of a filter (`writing` false) or of the data of a write.
    fn assignments(
        &mut self,
        model: &Model,
        specs: Option<&IndexMap<String, Scalar>>,
        scope: &Scope,
        at: &At,
        writing: bool,
    ) -> Vec<Assignment> {
        let mut assignments = Vec::new();
        for (field_name, source) in specs.into_iter().flatten() {
            let at = at.key(field_name);
            let Some(field) = model.field(field_name) else {
                let help = did_you_mean(field_name, model.fields.iter().map(|field| field.name.as_str()));
                self.sink.error_help(&at, format!("{} has no field `{field_name}`", model.name), help);
                continue;
            };
            if !field.is_column() {
                self.sink.error(&at, format!("`{field_name}` is a list of related records: it is not stored on {}", model.name));
                continue;
            }
            if writing && field.generated.is_some() {
                self.sink.error(&at, format!("`{field_name}` is set by the server"));
                continue;
            }
            if !writing && field.ty == Type::Password {
                self.sink.error(&at, "records cannot be searched by password");
                continue;
            }
            if let Some(value) = self.expression_of(source, &field.value_type(), scope, &at) {
                assignments.push(Assignment { field: field_name.clone(), value });
            }
        }
        assignments
    }

    fn order(&mut self, model: &Model, fields: &[String], at: &At) -> Vec<Order> {
        let mut order = Vec::new();
        for (index, written) in fields.iter().enumerate() {
            let (name, descending) = match written.strip_prefix('-') {
                Some(name) => (name, true),
                None => (written.as_str(), false),
            };
            match model.field(name) {
                Some(field) if field.is_column() && !matches!(field.ty, Type::Password | Type::Json) => {
                    order.push(Order { field: name.to_string(), descending });
                }
                Some(_) => self.sink.error(&at.index(index), format!("records cannot be sorted by `{name}`")),
                None => {
                    let help = did_you_mean(name, model.fields.iter().map(|field| field.name.as_str()));
                    self.sink.error_help(&at.index(index), format!("{} has no field `{name}`", model.name), help);
                }
            }
        }
        order
    }

    fn arguments(&mut self, callee: &Function, specs: Option<&IndexMap<String, Scalar>>, scope: &Scope, at: &At) -> Vec<Assignment> {
        let mut args = Vec::new();
        for (name, source) in specs.into_iter().flatten() {
            let Some(param) = callee.params.iter().find(|param| param.name == *name) else {
                let help = did_you_mean(name, callee.params.iter().map(|param| param.name.as_str()));
                self.sink.error_help(&at.key(name), format!("{} has no parameter `{name}`", callee.name), help);
                continue;
            };
            if let Some(value) = self.expression_of(source, &param_type(param), scope, &at.key(name)) {
                args.push(Assignment { field: name.clone(), value });
            }
        }
        let missing: Vec<String> = callee
            .params
            .iter()
            .filter(|param| !param.optional && !specs.is_some_and(|specs| specs.contains_key(&param.name)))
            .map(|param| format!("`{}`", param.name))
            .collect();
        if !missing.is_empty() {
            self.sink.error(at, format!("{} needs {}", callee.name, missing.join(", ")));
        }
        args
    }
}

/// Whether every path through the steps ends with `return` or `fail`.
fn terminates(steps: &[Step]) -> bool {
    match steps.last() {
        Some(Step::Return { .. } | Step::Fail { .. }) => true,
        Some(Step::If { then, otherwise, .. }) => terminates(then) && terminates(otherwise),
        _ => steps.iter().any(|step| matches!(step, Step::Return { .. } | Step::Fail { .. })),
    }
}

/// The variable compared with `null` by `op` in `x == null` or `null != x`.
fn null_check(condition: &Expr, op: BinaryOp) -> Option<&str> {
    let ExprKind::Binary { op: found, left, right } = &condition.kind else { return None };
    if *found != op {
        return None;
    }
    match (&left.kind, &right.kind) {
        (ExprKind::Var(name), ExprKind::Literal(Literal::Null)) | (ExprKind::Literal(Literal::Null), ExprKind::Var(name)) => Some(name),
        _ => None,
    }
}

fn narrow(scope: &mut Scope, name: &str) {
    if let Some(ty) = scope.get(name).filter(|ty| ty.is_optional()).map(|ty| ty.non_null().clone()) {
        scope.define(name, ty);
    }
}

/// The type of a parameter in expressions.
pub(crate) fn param_type(param: &Param) -> Type {
    if param.optional { Type::optional(param.ty.clone()) } else { param.ty.clone() }
}
