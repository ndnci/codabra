//! Authorization policies.

use codabra_config::Scalar;
use codabra_ir::{Policy, PolicyAction, PolicyRule, Type};

use super::Compiler;
use crate::diagnostic::At;
use crate::suggest::did_you_mean;

const ACTIONS: [&str; 4] = ["read", "create", "update", "delete"];

impl Compiler<'_> {
    pub(super) fn compile_policies(&mut self) {
        let collected = self.collected;
        for (name, item) in &collected.policies {
            let at = At::new(&item.file, "policies").key(name);
            if !self.check_type_name(name, "policy", &at) {
                continue;
            }
            if self.auth.is_none() {
                if collected.auth.is_some() {
                    continue;
                }
                self.sink.error_help(
                    &at,
                    "policies decide what an account may do, and the project has no accounts",
                    Some("add `auth` to `features`".into()),
                );
                continue;
            }
            let spec = &item.value;
            if !self.require_model(&spec.model, &at.key("model")) {
                continue;
            }
            if spec.rules.is_empty() {
                self.sink.error(&at.key("rules"), "a policy needs at least one rule: without rules, every action is denied");
            }
            let mut rules = Vec::new();
            for (index, rule) in spec.rules.iter().enumerate() {
                let at = at.key("rules").index(index);
                let mut actions = Vec::new();
                for written in rule.allow.to_vec() {
                    match PolicyAction::parse(&written) {
                        Some(action) if actions.contains(&action) => {
                            self.sink.warning(&at.key("allow"), format!("`{written}` is listed twice"))
                        }
                        Some(action) => actions.push(action),
                        None => {
                            let help = did_you_mean(&written, ACTIONS).or_else(|| Some(format!("actions: {}", ACTIONS.join(", "))));
                            self.sink.error_help(&at.key("allow"), format!("unknown action `{written}`"), help);
                        }
                    }
                }
                let condition = match &rule.when {
                    Some(source) => match self.condition(&spec.model, source, actions.contains(&PolicyAction::Create), &at.key("when")) {
                        Some(condition) => Some(condition),
                        None => continue,
                    },
                    None => None,
                };
                if !actions.is_empty() {
                    rules.push(PolicyRule { actions, condition });
                }
            }
            self.policies.push(Policy { name: name.clone(), model: spec.model.clone(), rules });
        }
    }

    fn condition(&mut self, model: &str, source: &Scalar, creating: bool, at: &At) -> Option<codabra_ir::Expr> {
        let mut scope = self.base_scope();
        if !creating {
            scope.define("resource", Type::Model(model.to_string()));
        }
        let source = match source {
            Scalar::String(text) if text.trim() == "owner" => {
                let Some(owner) = self.model(model).and_then(|model| model.owner.clone()) else {
                    self.sink.error_help(
                        at,
                        format!("`owner` needs an owner field on {model}"),
                        Some(format!("set `owner` on the model {model}")),
                    );
                    return None;
                };
                Scalar::String(format!("resource.{owner} == user.id"))
            }
            other => other.clone(),
        };
        if creating && crate::expr::parse(&source.to_source()).is_ok_and(|node| node.uses("resource")) {
            self.sink.error_help(
                at,
                "a rule that allows `create` cannot use `resource`: the record does not exist yet",
                Some("put `create` in a rule of its own".into()),
            );
            return None;
        }
        self.expression_of(&source, &Type::Bool, &scope, at)
    }
}
