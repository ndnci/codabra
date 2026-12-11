//! Value types.

use std::fmt;

use serde::{Serialize, Serializer};

/// The type of a field, a parameter or an expression.
///
/// Serialised as its canonical spelling, the one accepted in configuration files: `string`,
/// `int?`, `User`, `Tag[]`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Type {
    /// Short text, at most 255 characters in storage.
    String,
    /// Long text without a length limit.
    Text,
    /// Signed 64-bit integer.
    Int,
    /// 64-bit floating point number.
    Float,
    Bool,
    /// A UUID, written in its canonical lowercase hyphenated form.
    Uuid,
    /// A calendar date, `YYYY-MM-DD` in JSON.
    Date,
    /// An instant in UTC, RFC 3339 in JSON (`2025-01-31T12:00:00Z`).
    DateTime,
    /// Any JSON value, stored as is.
    Json,
    /// A secret that is stored hashed (Argon2id) and never returned. Only valid as a field type.
    Password,
    /// A value of a declared enumeration, a string in JSON.
    Enum(String),
    /// A record of a model. As a field, a relation; in expressions, see [`crate::Relation`].
    Model(String),
    List(Box<Type>),
    /// A value that may be `null`.
    Optional(Box<Type>),
    /// The type of the `null` literal. Never the type of a field or a parameter.
    Null,
}

impl Type {
    pub fn optional(inner: Type) -> Type {
        match inner {
            Type::Optional(_) | Type::Null => inner,
            other => Type::Optional(Box::new(other)),
        }
    }

    pub fn list(inner: Type) -> Type {
        Type::List(Box::new(inner))
    }

    /// The type without its optional wrapper.
    pub fn non_null(&self) -> &Type {
        match self {
            Type::Optional(inner) => inner,
            other => other,
        }
    }

    pub fn is_optional(&self) -> bool {
        matches!(self, Type::Optional(_) | Type::Null)
    }

    pub fn is_numeric(&self) -> bool {
        matches!(self, Type::Int | Type::Float)
    }

    /// Types with a total order: numbers, texts, dates and instants.
    pub fn is_ordered(&self) -> bool {
        matches!(self, Type::Int | Type::Float | Type::String | Type::Text | Type::Date | Type::DateTime)
    }

    pub fn is_textual(&self) -> bool {
        matches!(self, Type::String | Type::Text)
    }

    /// Spelling of a scalar type name, if `name` is one.
    pub fn scalar(name: &str) -> Option<Type> {
        Some(match name {
            "string" => Type::String,
            "text" => Type::Text,
            "int" => Type::Int,
            "float" => Type::Float,
            "bool" => Type::Bool,
            "uuid" => Type::Uuid,
            "date" => Type::Date,
            "datetime" => Type::DateTime,
            "json" => Type::Json,
            "password" => Type::Password,
            _ => return None,
        })
    }

    /// Names of the scalar types, for help messages.
    pub const SCALARS: [&'static str; 10] = ["string", "text", "int", "float", "bool", "uuid", "date", "datetime", "json", "password"];
}

impl fmt::Display for Type {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Type::String => f.write_str("string"),
            Type::Text => f.write_str("text"),
            Type::Int => f.write_str("int"),
            Type::Float => f.write_str("float"),
            Type::Bool => f.write_str("bool"),
            Type::Uuid => f.write_str("uuid"),
            Type::Date => f.write_str("date"),
            Type::DateTime => f.write_str("datetime"),
            Type::Json => f.write_str("json"),
            Type::Password => f.write_str("password"),
            Type::Enum(name) | Type::Model(name) => f.write_str(name),
            Type::List(inner) => write!(f, "{inner}[]"),
            Type::Optional(inner) => write!(f, "{inner}?"),
            Type::Null => f.write_str("null"),
        }
    }
}

impl Serialize for Type {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spells_composite_types() {
        assert_eq!(Type::optional(Type::list(Type::Model("Tag".into()))).to_string(), "Tag[]?");
        assert_eq!(Type::list(Type::optional(Type::Int)).to_string(), "int?[]");
    }

    #[test]
    fn optional_does_not_nest() {
        assert_eq!(Type::optional(Type::optional(Type::Int)), Type::optional(Type::Int));
        assert_eq!(Type::optional(Type::Null), Type::Null);
    }
}
