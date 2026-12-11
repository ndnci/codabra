//! Enumerations, models and authentication.

use std::collections::HashSet;

use codabra_config::{FieldDetail, RuleDetail, RuleSpec, Scalar};
use codabra_ir::{Auth, DefaultValue, Enum, Field, Generated, Model, Relation, Rule, RuleKind, Type, Visibility, naming};

use super::Compiler;
use crate::collect::field_detail;
use crate::diagnostic::At;
use crate::expr::check::{is_date, is_datetime, is_uuid};
use crate::suggest::did_you_mean;

const TIMESTAMPS: [&str; 2] = ["createdAt", "updatedAt"];

impl Compiler<'_> {
    pub(super) fn compile_enums(&mut self) {
        for (name, item) in &self.collected.enums {
            let at = At::new(&item.file, "enums").key(name);
            if !self.check_type_name(name, "enum", &at) {
                continue;
            }
            if Type::scalar(name).is_some() {
                self.sink.error(&at, format!("`{name}` is a built-in type"));
                continue;
            }
            if let Some(values) = self.check_enum_values(&item.value, &at) {
                self.enums.push(Enum { name: name.clone(), values });
            }
        }
    }

    fn check_enum_values(&mut self, values: &[String], at: &At) -> Option<Vec<String>> {
        if values.is_empty() {
            self.sink.error(at, "an enum needs at least one value");
            return None;
        }
        let mut seen = HashSet::new();
        let mut valid = true;
        for (index, value) in values.iter().enumerate() {
            let well_formed = value.chars().next().is_some_and(|first| first.is_ascii_alphabetic())
                && value.chars().all(|character| character.is_ascii_alphanumeric() || character == '_');
            if !well_formed {
                self.sink.error(&at.index(index), format!("enum values are letters, digits and `_`, starting with a letter: `{value}`"));
                valid = false;
            } else if !seen.insert(value.to_lowercase()) {
                self.sink.error(&at.index(index), format!("`{value}` is listed twice (values are compared without case)"));
                valid = false;
            }
        }
        valid.then(|| values.to_vec())
    }

    pub(super) fn compile_models(&mut self) {
        // Every model name is known before any field is read, so fields can refer to models
        // declared later or in other files.
        let mut tables: Vec<(String, String)> = Vec::new();
        for (name, item) in &self.collected.models {
            let at = At::new(&item.file, "models").key(name);
            if !self.check_type_name(name, "model", &at) {
                continue;
            }
            if Type::scalar(name).is_some() || self.enums.iter().any(|enumeration| enumeration.name == *name) {
                self.sink.error(&at, format!("`{name}` is already the name of a type"));
                continue;
            }
            let table = item.spec.table.clone().unwrap_or_else(|| naming::table_name(name));
            let valid_table = table.chars().next().is_some_and(|first| first.is_ascii_lowercase() || first == '_')
                && table.chars().all(|character| character.is_ascii_lowercase() || character.is_ascii_digit() || character == '_');
            if !valid_table {
                self.sink.error(&at.key("table"), format!("table names are lowercase letters, digits and `_`: `{table}`"));
            } else if let Some((other, _)) = tables.iter().find(|(_, existing)| *existing == table) {
                self.sink.error(&at.key("table"), format!("the table `{table}` is already used by the model `{other}`"));
            }
            tables.push((name.clone(), table.clone()));
            self.models.push(Model {
                name: name.clone(),
                table,
                fields: Vec::new(),
                owner: None,
                description: item.spec.description.clone(),
            });
        }

        let names: Vec<String> = self.models.iter().map(|model| model.name.clone()).collect();
        for name in names {
            let Some(item) = self.collected.models.get(&name) else { continue };
            let mut fields = vec![generated_field("id", Type::Uuid, Generated::Uuid)];
            for (field_name, spec) in &item.spec.fields {
                let file = item.field_files.get(field_name).unwrap_or(&item.file);
                let at = At::new(file, "models").key(&name).key("fields").key(field_name);
                if field_name == "id" {
                    self.sink.error(&at, "`id` is implicit: every model has a UUID `id`");
                    continue;
                }
                if item.spec.timestamps && TIMESTAMPS.contains(&field_name.as_str()) {
                    self.sink.error(&at, format!("`{field_name}` is added by `timestamps: true`"));
                    continue;
                }
                if !self.check_variable_name(field_name, "field", &at) {
                    continue;
                }
                if let Some(field) = self.compile_field(&name, field_name, &field_detail(spec), &at) {
                    fields.push(field);
                }
            }
            if item.spec.timestamps {
                fields.push(generated_field("createdAt", Type::DateTime, Generated::CreatedAt));
                fields.push(generated_field("updatedAt", Type::DateTime, Generated::UpdatedAt));
            }
            if let Some(model) = self.models.iter_mut().find(|model| model.name == name) {
                model.fields = fields;
            }
        }
    }

    fn compile_field(&mut self, model: &str, name: &str, detail: &FieldDetail, at: &At) -> Option<Field> {
        let (ty, list, mut optional) = match (&detail.ty, &detail.values) {
            (Some(_), Some(_)) => {
                self.sink.error(at, "give either `type` or `enum`, not both");
                return None;
            }
            (None, None) => {
                self.sink.error(at, "missing `type`");
                return None;
            }
            (None, Some(values)) => {
                let enum_name = format!("{model}{}", naming::pascal_case(name));
                if self.enums.iter().any(|enumeration| enumeration.name == enum_name) || self.model(&enum_name).is_some() {
                    self.sink.error(
                        at,
                        format!("the enum of this field would be named `{enum_name}`, which is already taken: declare it under `enums`"),
                    );
                    return None;
                }
                let values = self.check_enum_values(values, &at.key("enum"))?;
                self.enums.push(Enum { name: enum_name.clone(), values });
                (Type::Enum(enum_name), false, false)
            }
            (Some(written), None) => {
                let resolved = self.resolve_type(written, &at.key("type"))?;
                (resolved.ty, resolved.list, resolved.optional)
            }
        };
        match detail.optional {
            Some(false) if optional => {
                self.sink.error(at, "the type ends with `?` but `optional` is false");
                return None;
            }
            Some(value) => optional |= value,
            None => {}
        }

        let relation = match (&ty, list) {
            (Type::Model(target), false) => Some(Relation::BelongsTo { model: target.clone() }),
            (Type::Model(target), true) => Some(match &detail.via {
                Some(via) => Relation::HasMany { model: target.clone(), via: via.clone() },
                None => Relation::ManyToMany { model: target.clone() },
            }),
            (_, true) => {
                self.sink
                    .error(&at.key("type"), format!("lists of values are not supported: use a related model, or `json` to store `{ty}[]`"));
                return None;
            }
            (_, false) => None,
        };
        if detail.via.is_some() && !list {
            self.sink.error(&at.key("via"), "`via` applies to a list of a model (`Post[]`)");
        }

        let is_list_relation = matches!(relation, Some(Relation::HasMany { .. } | Relation::ManyToMany { .. }));
        if is_list_relation {
            let misplaced: Vec<&str> = [
                (optional, "optional"),
                (detail.unique, "unique"),
                (detail.default.is_some(), "default"),
                (!detail.rules.is_empty(), "rules"),
                (detail.readonly, "readonly"),
                (detail.private, "private"),
            ]
            .into_iter()
            .filter_map(|(set, key)| set.then_some(key))
            .collect();
            if !misplaced.is_empty() {
                self.sink.error(at, format!("a list of related records cannot be {}", misplaced.join(", ")));
            }
            optional = false;
        }

        if detail.unique && matches!(ty, Type::Text | Type::Json | Type::Password) {
            self.sink.error(&at.key("unique"), format!("a {ty} field cannot be unique"));
        }

        let visibility = match (ty == Type::Password, detail.readonly, detail.private) {
            (_, true, true) => {
                self.sink.error(at, "a field cannot be both `readonly` and `private`");
                Visibility::Hidden
            }
            (true, true, _) | (true, _, true) => {
                self.sink.error(at, "a password field is always write-only: remove `readonly` and `private`");
                Visibility::WriteOnly
            }
            (true, false, false) => Visibility::WriteOnly,
            (false, true, false) => Visibility::ReadOnly,
            (false, false, true) => Visibility::Hidden,
            (false, false, false) => Visibility::Public,
        };

        let default = match &detail.default {
            Some(_) if is_list_relation => None,
            Some(_) if matches!(relation, Some(Relation::BelongsTo { .. })) => {
                self.sink.error(&at.key("default"), "a relation cannot have a default");
                None
            }
            Some(value) => self.compile_default(value, &ty, &at.key("default")),
            None => None,
        };
        let rules = self.compile_rules(&detail.rules, &ty, &at.key("rules"));

        Some(Field {
            name: name.to_string(),
            ty: if list { Type::list(ty) } else { ty },
            optional,
            unique: detail.unique,
            default,
            generated: None,
            relation,
            visibility,
            rules,
            description: detail.description.clone(),
        })
    }

    fn compile_default(&mut self, value: &Scalar, ty: &Type, at: &At) -> Option<DefaultValue> {
        let mismatch = |expected: &str| format!("the default of a {ty} field must be {expected}");
        let result = match (ty, value) {
            (_, Scalar::Null(())) => Err("a default cannot be null: an optional field is already null when not sent".to_string()),
            (Type::String | Type::Text, Scalar::String(text)) => Ok(DefaultValue::String(text.clone())),
            (Type::String | Type::Text, _) => Err(mismatch("a text")),
            (Type::Enum(name), Scalar::String(text)) => {
                let values = self
                    .enums
                    .iter()
                    .find(|enumeration| enumeration.name == *name)
                    .map(|enumeration| enumeration.values.clone())
                    .unwrap_or_default();
                if values.contains(text) {
                    Ok(DefaultValue::String(text.clone()))
                } else {
                    Err(format!("`{text}` is not a value of {name} ({})", values.join(", ")))
                }
            }
            (Type::Enum(_), _) => Err(mismatch("one of its values")),
            (Type::Int, Scalar::Int(number)) => Ok(DefaultValue::Int(*number)),
            (Type::Int, _) => Err(mismatch("an integer")),
            (Type::Float, Scalar::Int(number)) => Ok(DefaultValue::Float(*number as f64)),
            (Type::Float, Scalar::Float(number)) => Ok(DefaultValue::Float(*number)),
            (Type::Float, _) => Err(mismatch("a number")),
            (Type::Bool, Scalar::Bool(flag)) => Ok(DefaultValue::Bool(*flag)),
            (Type::Bool, _) => Err(mismatch("true or false")),
            (Type::Uuid, Scalar::String(text)) if is_uuid(text) => Ok(DefaultValue::String(text.clone())),
            (Type::Uuid, _) => Err(mismatch("a UUID")),
            (Type::Date, Scalar::String(text)) if text == "now" || text == "today" => Ok(DefaultValue::Now),
            (Type::Date, Scalar::String(text)) if is_date(text) => Ok(DefaultValue::String(text.clone())),
            (Type::Date, _) => Err(mismatch("`today` or a date (YYYY-MM-DD)")),
            (Type::DateTime, Scalar::String(text)) if text == "now" => Ok(DefaultValue::Now),
            (Type::DateTime, Scalar::String(text)) if is_datetime(text) => Ok(DefaultValue::String(text.clone())),
            (Type::DateTime, _) => Err(mismatch("`now` or a date and time (RFC 3339)")),
            (Type::Password, _) => Err("a password cannot have a default".to_string()),
            _ => Err(format!("a {ty} field cannot have a default")),
        };
        match result {
            Ok(default) => Some(default),
            Err(message) => {
                self.sink.error(at, message);
                None
            }
        }
    }

    /// Validation rules of a field or a parameter of type `ty`.
    pub(super) fn compile_rules(&mut self, specs: &[RuleSpec], ty: &Type, at: &At) -> Vec<Rule> {
        let mut rules = Vec::new();
        for (index, spec) in specs.iter().enumerate() {
            let at = at.index(index);
            let (kind, message) = match spec {
                RuleSpec::Short(name) => match name.as_str() {
                    "not_blank" => (RuleKind::NotBlank, None),
                    "email" => (RuleKind::Email, None),
                    "url" => (RuleKind::Url, None),
                    "min_length" | "max_length" | "min" | "max" | "pattern" => {
                        self.sink.error(&at, format!("`{name}` needs a value: `{{ {name}: ... }}`"));
                        continue;
                    }
                    _ => {
                        let help = did_you_mean(name, ["not_blank", "email", "url", "min_length", "max_length", "min", "max", "pattern"]);
                        self.sink.error_help(&at, format!("unknown rule `{name}`"), help);
                        continue;
                    }
                },
                RuleSpec::Full(detail) => match rule_from_detail(detail) {
                    Ok(kind) => (kind, detail.message.clone()),
                    Err(message) => {
                        self.sink.error(&at, message);
                        continue;
                    }
                },
            };
            let applies = match &kind {
                RuleKind::Min(_) | RuleKind::Max(_) => ty.is_numeric(),
                _ => ty.is_textual() || *ty == Type::Password,
            };
            if !applies {
                let expected = if matches!(kind, RuleKind::Min(_) | RuleKind::Max(_)) { "numbers" } else { "texts" };
                self.sink.error(&at, format!("`{}` applies to {expected}, and this value is a {ty}", kind.name()));
                continue;
            }
            if let RuleKind::Pattern(pattern) = &kind
                && let Some(problem) = unportable_pattern(pattern)
            {
                self.sink.error(&at, format!("this pattern {problem}: patterns must work in every target language"));
                continue;
            }
            rules.push(Rule { kind, message });
        }
        rules
    }

    pub(super) fn compile_auth(&mut self) {
        let Some(item) = &self.collected.auth else { return };
        let spec = item.value.clone();
        let at = At::new(&item.file, "auth");
        if !self.require_model(&spec.model, &at.key("model")) {
            return;
        }
        let Some(model) = self.model(&spec.model).cloned() else { return };
        let mut valid = true;
        match model.field(&spec.identifier) {
            None => {
                let help = did_you_mean(&spec.identifier, model.fields.iter().map(|field| field.name.as_str()));
                self.sink.error_help(&at.key("identifier"), format!("{} has no field `{}`", model.name, spec.identifier), help);
                valid = false;
            }
            Some(field) if field.ty != Type::String || field.optional || !field.unique => {
                self.sink.error(&at.key("identifier"), format!("`{}` must be a required, unique `string` field", spec.identifier));
                valid = false;
            }
            Some(_) => {}
        }
        match model.field(&spec.password) {
            None => {
                self.sink.error(&at.key("password"), format!("{} has no field `{}`", model.name, spec.password));
                valid = false;
            }
            Some(field) if field.ty != Type::Password || field.optional => {
                self.sink.error(&at.key("password"), format!("`{}` must be a required `password` field", spec.password));
                valid = false;
            }
            Some(_) => {}
        }
        let session_days = spec.session_days.unwrap_or(30);
        if !(1..=3650).contains(&session_days) {
            self.sink.error(&at.key("session_days"), "sessions last between 1 and 3650 days");
            valid = false;
        }
        if valid {
            self.auth = Some(Auth { model: spec.model, identifier: spec.identifier, password: spec.password, session_days });
        }
    }

    /// Checks `via` of has-many relations and the owner of each model; owners become read-only.
    pub(super) fn check_relations_and_owners(&mut self) {
        let snapshot = self.models.clone();
        for model in &snapshot {
            let Some(item) = self.collected.models.get(&model.name) else { continue };
            for field in &model.fields {
                let Some(Relation::HasMany { model: target, via }) = &field.relation else { continue };
                let file = item.field_files.get(&field.name).unwrap_or(&item.file);
                let at = At::new(file, "models").key(&model.name).key("fields").key(&field.name).key("via");
                let Some(target_model) = snapshot.iter().find(|candidate| candidate.name == *target) else { continue };
                match target_model.field(via) {
                    Some(Field { relation: Some(Relation::BelongsTo { model: back }), .. }) if *back == model.name => {}
                    Some(_) => {
                        self.sink.error(&at, format!("`{target}.{via}` must be a relation to {} (`{via}: {}`)", model.name, model.name))
                    }
                    None => {
                        let help = did_you_mean(via, target_model.fields.iter().map(|field| field.name.as_str()));
                        self.sink.error_help(&at, format!("{target} has no field `{via}`"), help);
                    }
                }
            }

            let Some(owner) = &item.spec.owner else { continue };
            let at = At::new(&item.file, "models").key(&model.name).key("owner");
            let Some(auth) = &self.auth else {
                self.sink.error(&at, "an owner is an account: the project needs authentication (an `auth` section or the `auth` feature)");
                continue;
            };
            match model.field(owner) {
                Some(Field { relation: Some(Relation::BelongsTo { model: target }), optional: false, .. }) if *target == auth.model => {
                    if let Some(model) = self.models.iter_mut().find(|candidate| candidate.name == model.name) {
                        model.owner = Some(owner.clone());
                        if let Some(field) = model.fields.iter_mut().find(|field| field.name == *owner) {
                            field.visibility = Visibility::ReadOnly;
                        }
                    }
                }
                Some(_) => {
                    self.sink.error(&at, format!("`{owner}` must be a required relation to {} (`{owner}: {}`)", auth.model, auth.model))
                }
                None => {
                    let help = did_you_mean(owner, model.fields.iter().map(|field| field.name.as_str()));
                    self.sink.error_help(&at, format!("{} has no field `{owner}`", model.name), help);
                }
            }
        }
    }
}

fn generated_field(name: &str, ty: Type, generated: Generated) -> Field {
    Field {
        name: name.into(),
        ty,
        optional: false,
        unique: false,
        default: None,
        generated: Some(generated),
        relation: None,
        visibility: Visibility::ReadOnly,
        rules: Vec::new(),
        description: None,
    }
}

fn rule_from_detail(detail: &RuleDetail) -> Result<RuleKind, String> {
    let mut kinds = Vec::new();
    let flag = |value: Option<bool>, kind: RuleKind, kinds: &mut Vec<RuleKind>| {
        if value == Some(true) {
            kinds.push(kind);
        }
    };
    flag(detail.not_blank, RuleKind::NotBlank, &mut kinds);
    flag(detail.email, RuleKind::Email, &mut kinds);
    flag(detail.url, RuleKind::Url, &mut kinds);
    if let Some(length) = detail.min_length {
        kinds.push(RuleKind::MinLength(length));
    }
    if let Some(length) = detail.max_length {
        kinds.push(RuleKind::MaxLength(length));
    }
    if let Some(value) = detail.min {
        kinds.push(RuleKind::Min(value));
    }
    if let Some(value) = detail.max {
        kinds.push(RuleKind::Max(value));
    }
    if let Some(pattern) = &detail.pattern {
        kinds.push(RuleKind::Pattern(pattern.clone()));
    }
    match kinds.len() {
        1 => Ok(kinds.remove(0)),
        0 => Err("a rule needs one of not_blank, email, url, min_length, max_length, min, max or pattern".into()),
        _ => Err("write one rule per list item".into()),
    }
}

/// Why a regular expression would not behave the same in Go (RE2), PHP (PCRE) and JavaScript.
fn unportable_pattern(pattern: &str) -> Option<&'static str> {
    if ["(?=", "(?!", "(?<=", "(?<!"].iter().any(|construct| pattern.contains(construct)) {
        return Some("uses look-around");
    }
    if pattern.contains("(?P<") || pattern.contains("(?<") {
        return Some("uses named groups");
    }
    let bytes = pattern.as_bytes();
    if bytes.windows(2).any(|pair| pair[0] == b'\\' && pair[1].is_ascii_digit() && pair[1] != b'0') {
        return Some("uses back-references");
    }
    if pattern.contains("*+") || pattern.contains("++") || pattern.contains("?+") || pattern.contains("(?>") {
        return Some("uses possessive or atomic groups");
    }
    None
}
