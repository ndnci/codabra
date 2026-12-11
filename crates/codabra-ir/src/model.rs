//! Models, fields, enumerations and validation rules.

use serde::Serialize;

use crate::types::Type;

/// A named set of string values.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Enum {
    pub name: String,
    pub values: Vec<String>,
}

/// A persisted entity, one table.
///
/// Every model has an `id` field (a UUID generated on creation) as its first field. With
/// timestamps, `createdAt` and `updatedAt` follow it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Model {
    pub name: String,
    /// Table name: the snake_case plural of the name unless configured.
    pub table: String,
    pub fields: Vec<Field>,
    /// A belongs-to field pointing at the authentication model. When a record is created
    /// through an endpoint, it is set to the authenticated account and not read from the body;
    /// `when: owner` in a policy compares it with the account.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

impl Model {
    pub fn field(&self, name: &str) -> Option<&Field> {
        self.fields.iter().find(|field| field.name == name)
    }

    /// Fields stored as columns: everything but has-many and many-to-many relations.
    pub fn columns(&self) -> impl Iterator<Item = &Field> {
        self.fields.iter().filter(|field| field.is_column())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Field {
    pub name: String,
    /// The value type, without optionality: a belongs-to relation has the related model type,
    /// a has-many or many-to-many relation a list of it.
    #[serde(rename = "type")]
    pub ty: Type,
    #[serde(skip_serializing_if = "is_false")]
    pub optional: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub unique: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default: Option<DefaultValue>,
    /// Set by the server, never by a client: identifiers and timestamps.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub generated: Option<Generated>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relation: Option<Relation>,
    #[serde(skip_serializing_if = "Visibility::is_public")]
    pub visibility: Visibility,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<Rule>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

impl Field {
    pub fn is_column(&self) -> bool {
        !matches!(self.relation, Some(Relation::HasMany { .. } | Relation::ManyToMany { .. }))
    }

    /// Whether a client must send this field when it creates a record.
    pub fn required_on_create(&self) -> bool {
        !self.optional && self.default.is_none() && self.generated.is_none() && self.is_column()
    }

    /// The type of the field in expressions and in JSON: a belongs-to relation holds the id of
    /// the related record.
    pub fn value_type(&self) -> Type {
        let base = match (&self.relation, &self.ty) {
            (Some(Relation::BelongsTo { .. }), _) => Type::Uuid,
            (_, ty) => ty.clone(),
        };
        if self.optional { Type::optional(base) } else { base }
    }
}

/// How a field relates to another model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Relation {
    /// The field stores the id of one record of `model` (a foreign key).
    BelongsTo { model: String },
    /// The records of `model` whose belongs-to field `via` points at this record. Not stored.
    HasMany { model: String, via: String },
    /// Records linked through a join table named after both tables.
    ManyToMany { model: String },
}

/// A value the server writes itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Generated {
    /// A random (version 4) UUID on creation.
    Uuid,
    /// The current instant on creation.
    CreatedAt,
    /// The current instant on creation and on every update.
    UpdatedAt,
}

/// Value of a field that a client did not send on creation.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum DefaultValue {
    String(String),
    Int(i64),
    Float(f64),
    Bool(bool),
    /// The current instant (`datetime`) or day in UTC (`date`).
    Now,
}

/// Who sees a field through the API.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Visibility {
    /// Read and written by clients.
    #[default]
    Public,
    /// Returned, but set only by the server (generated fields, `readonly: true`).
    ReadOnly,
    /// Accepted from clients, never returned (passwords).
    WriteOnly,
    /// Neither returned nor accepted: only functions read and write it.
    Hidden,
}

impl Visibility {
    pub fn is_public(&self) -> bool {
        *self == Visibility::Public
    }

    pub fn readable(&self) -> bool {
        matches!(self, Visibility::Public | Visibility::ReadOnly)
    }

    pub fn writable(&self) -> bool {
        matches!(self, Visibility::Public | Visibility::WriteOnly)
    }
}

/// A validation rule checked on every value a client sends.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Rule {
    #[serde(flatten)]
    pub kind: RuleKind,
    /// Message returned instead of [`RuleKind::default_message`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

impl Rule {
    pub fn message(&self) -> String {
        self.message.clone().unwrap_or_else(|| self.kind.default_message())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "rule", content = "value", rename_all = "snake_case")]
pub enum RuleKind {
    /// At least one character that is not white space.
    NotBlank,
    /// Matches [`EMAIL_PATTERN`].
    Email,
    /// An absolute `http` or `https` URL: matches [`URL_PATTERN`].
    Url,
    /// Length in Unicode scalar values.
    MinLength(u64),
    MaxLength(u64),
    Min(f64),
    Max(f64),
    /// A regular expression the whole value must match, in the common subset of RE2, PCRE and
    /// ECMAScript syntaxes (no look-around, no back-references).
    Pattern(String),
}

impl RuleKind {
    /// The message every target returns when the rule fails, so that responses are identical.
    pub fn default_message(&self) -> String {
        match self {
            RuleKind::NotBlank => "must not be blank".into(),
            RuleKind::Email => "must be a valid email address".into(),
            RuleKind::Url => "must be a valid URL".into(),
            RuleKind::MinLength(n) => format!("must be at least {n} characters long"),
            RuleKind::MaxLength(n) => format!("must be at most {n} characters long"),
            RuleKind::Min(n) => format!("must be at least {}", trim_float(*n)),
            RuleKind::Max(n) => format!("must be at most {}", trim_float(*n)),
            RuleKind::Pattern(_) => "has an invalid format".into(),
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            RuleKind::NotBlank => "not_blank",
            RuleKind::Email => "email",
            RuleKind::Url => "url",
            RuleKind::MinLength(_) => "min_length",
            RuleKind::MaxLength(_) => "max_length",
            RuleKind::Min(_) => "min",
            RuleKind::Max(_) => "max",
            RuleKind::Pattern(_) => "pattern",
        }
    }
}

/// The `email` rule, in the syntax every target's regular expressions accept.
pub const EMAIL_PATTERN: &str = r"^[^\s@]+@[^\s@]+\.[^\s@]+$";

/// The `url` rule.
pub const URL_PATTERN: &str = r"^https?://[^\s/?#]+([/?#]\S*)?$";

fn trim_float(value: f64) -> String {
    if value.fract() == 0.0 && value.abs() < 1e15 { format!("{}", value as i64) } else { value.to_string() }
}

fn is_false(value: &bool) -> bool {
    !*value
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_print_whole_numbers_without_decimals() {
        assert_eq!(RuleKind::Min(3.0).default_message(), "must be at least 3");
        assert_eq!(RuleKind::Max(2.5).default_message(), "must be at most 2.5");
    }
}
