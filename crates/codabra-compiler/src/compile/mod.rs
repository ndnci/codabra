//! Turns the collected definitions into the canonical model, one section at a time: each
//! section only refers to the ones compiled before it.

mod endpoints;
mod functions;
mod models;
mod policies;
mod views;

use codabra_config::Scalar;
use codabra_ir::{Auth, Endpoint, Enum, EventHandler, Expr, Function, Model, Policy, Type, View, naming};

use crate::collect::Collected;
use crate::diagnostic::{At, Sink};
use crate::expr::{self, Env, Scope, assignable};
use crate::suggest::did_you_mean;

/// Names a variable, parameter or field may not take.
pub(crate) const RESERVED: [&str; 9] = ["user", "resource", "true", "false", "null", "and", "or", "not", "in"];

pub(crate) struct Compiler<'c> {
    pub sink: &'c mut Sink,
    pub collected: &'c Collected,
    pub enums: Vec<Enum>,
    pub models: Vec<Model>,
    pub auth: Option<Auth>,
    pub functions: Vec<Function>,
    pub policies: Vec<Policy>,
    pub endpoints: Vec<Endpoint>,
    /// Where each endpoint is defined, in the order of `endpoints`.
    pub endpoint_origins: Vec<At>,
    pub events: Vec<EventHandler>,
    pub views: Vec<View>,
}

impl<'c> Compiler<'c> {
    pub fn new(collected: &'c Collected, sink: &'c mut Sink) -> Compiler<'c> {
        Compiler {
            sink,
            collected,
            enums: Vec::new(),
            models: Vec::new(),
            auth: None,
            functions: Vec::new(),
            policies: Vec::new(),
            endpoints: Vec::new(),
            endpoint_origins: Vec::new(),
            events: Vec::new(),
            views: Vec::new(),
        }
    }

    pub fn run(&mut self) {
        self.compile_enums();
        self.compile_models();
        self.compile_auth();
        self.check_relations_and_owners();
        self.compile_function_signatures();
        self.compile_function_bodies();
        self.compile_policies();
        self.compile_endpoints();
        self.compile_events();
        self.compile_views();
    }

    pub fn model(&self, name: &str) -> Option<&Model> {
        self.models.iter().find(|model| model.name == name)
    }

    pub fn model_names(&self) -> impl Iterator<Item = &str> {
        self.models.iter().map(|model| model.name.as_str())
    }

    /// Reports an unknown model and returns `false`.
    pub fn require_model(&mut self, name: &str, at: &At) -> bool {
        if self.model(name).is_some() {
            return true;
        }
        let help = did_you_mean(name, self.models.iter().map(|model| model.name.as_str()));
        self.sink.error_help(at, format!("unknown model `{name}`"), help);
        false
    }

    /// The type of `user` in expressions, when the project has authentication.
    pub fn user_type(&self) -> Option<Type> {
        self.auth.as_ref().map(|auth| Type::optional(Type::Model(auth.model.clone())))
    }

    /// A scope with `user` defined when the project has authentication.
    pub fn base_scope(&self) -> Scope {
        let mut scope = Scope::new();
        if let Some(user) = self.user_type() {
            scope.define("user", user);
        }
        scope
    }

    /// Parses and types an expression written as a YAML scalar.
    pub fn expression(&mut self, source: &Scalar, scope: &Scope, at: &At) -> Option<Expr> {
        let text = source.to_source();
        let env = Env { models: &self.models, enums: &self.enums, scope };
        match expr::compile(&text, &env) {
            Ok(expression) => Some(expression),
            Err(error) => {
                let message = if text.split_whitespace().count() > 1 || error.column > 1 {
                    format!("{} (column {} of `{text}`)", error.message, error.column)
                } else {
                    error.message
                };
                self.sink.error_help(at, message, error.help);
                None
            }
        }
    }

    /// An expression whose value is stored where a `target` is expected.
    pub fn expression_of(&mut self, source: &Scalar, target: &Type, scope: &Scope, at: &At) -> Option<Expr> {
        let expression = self.expression(source, scope, at)?;
        let env = Env { models: &self.models, enums: &self.enums, scope };
        match assignable(&expression, target, &env) {
            Ok(()) => Some(expression),
            Err(reason) => {
                self.sink.error(at, format!("`{expression}`: {reason}"));
                None
            }
        }
    }

    /// Resolves a written type (`string`, `Role?`, `User`, `Tag[]`).
    pub fn resolve_type(&mut self, text: &str, at: &At) -> Option<TypeRef> {
        let written = text.trim();
        let (rest, optional) = match written.strip_suffix('?') {
            Some(rest) => (rest.trim_end(), true),
            None => (written, false),
        };
        let (base, list) = match rest.strip_suffix("[]") {
            Some(base) => (base.trim_end(), true),
            None => (rest, false),
        };
        if base.is_empty()
            || base.ends_with("[]")
            || base.ends_with('?')
            || !base.chars().all(|character| character.is_ascii_alphanumeric())
        {
            self.sink.error(at, format!("`{written}` is not a type: write a name, optionally followed by `[]` and `?` (`Tag[]`, `int?`)"));
            return None;
        }
        let ty = if let Some(scalar) = Type::scalar(base) {
            scalar
        } else if self.enums.iter().any(|enumeration| enumeration.name == base) {
            Type::Enum(base.to_string())
        } else if self.model(base).is_some() {
            Type::Model(base.to_string())
        } else {
            let candidates: Vec<&str> = Type::SCALARS
                .iter()
                .copied()
                .chain(self.enums.iter().map(|enumeration| enumeration.name.as_str()))
                .chain(self.model_names())
                .collect();
            let help = did_you_mean(base, candidates.iter().copied()).or_else(|| Some(format!("types: {}", Type::SCALARS.join(", "))));
            self.sink.error_help(at, format!("unknown type `{base}`"), help);
            return None;
        };
        Some(TypeRef { ty, list, optional })
    }

    /// Checks that a name is a camelCase identifier that is not reserved.
    pub fn check_variable_name(&mut self, name: &str, what: &str, at: &At) -> bool {
        if !naming::is_camel_case(name) {
            self.sink.error(at, format!("{what} names are camelCase (letters and digits, starting with a lowercase letter): `{name}`"));
            false
        } else if RESERVED.contains(&name) {
            self.sink.error(at, format!("`{name}` is reserved and cannot name a {what}"));
            false
        } else {
            true
        }
    }

    pub fn check_type_name(&mut self, name: &str, what: &str, at: &At) -> bool {
        if naming::is_pascal_case(name) {
            true
        } else {
            self.sink.error(at, format!("{what} names are PascalCase (letters and digits, starting with an uppercase letter): `{name}`"));
            false
        }
    }
}

/// A resolved written type.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TypeRef {
    pub ty: Type,
    pub list: bool,
    pub optional: bool,
}

impl TypeRef {
    /// The full type, as a value: `Tag[]?`.
    pub fn to_type(&self) -> Type {
        let ty = if self.list { Type::list(self.ty.clone()) } else { self.ty.clone() };
        if self.optional { Type::optional(ty) } else { ty }
    }
}
