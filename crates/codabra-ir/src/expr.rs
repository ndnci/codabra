//! Typed expressions.
//!
//! The expression language is deliberately small so that every target can map it one to one:
//! literals, variables, field access, unary and binary operators and a fixed set of
//! [`Builtin`] functions. Every node carries its [`Type`], so a target can pick the right
//! construct (string concatenation versus addition, null-safe access, integer division).

use std::fmt;

use serde::{Serialize, Serializer};

use crate::types::Type;

#[derive(Debug, Clone, PartialEq)]
pub struct Expr {
    pub kind: ExprKind,
    pub ty: Type,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ExprKind {
    Literal(Literal),
    /// A parameter, a step result, `user` (the authenticated account) or `resource` (the
    /// record a policy rule is checked against).
    Var(String),
    /// Field access. On an optional record it is null-safe: the result is `null` when the
    /// record is `null`.
    Member {
        object: Box<Expr>,
        field: String,
    },
    Unary {
        op: UnaryOp,
        operand: Box<Expr>,
    },
    Binary {
        op: BinaryOp,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    Call {
        function: Builtin,
        args: Vec<Expr>,
    },
    List(Vec<Expr>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Literal {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    String(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    Not,
    Neg,
}

/// Binary operators.
///
/// Semantics shared by every target:
/// - `+` adds numbers or concatenates strings (the result type says which);
/// - `/` on two integers truncates toward zero; `%` takes the sign of the dividend;
/// - `==` and `!=` compare values; comparing an optional value with a non-optional one is
///   `false` (or `true` for `!=`) when the optional value is `null`;
/// - `&&` and `||` short-circuit; `??` returns its left operand unless it is `null`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOp {
    Coalesce,
    Or,
    And,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    In,
    Add,
    Sub,
    Mul,
    Div,
    Rem,
}

impl BinaryOp {
    pub fn symbol(self) -> &'static str {
        match self {
            BinaryOp::Coalesce => "??",
            BinaryOp::Or => "||",
            BinaryOp::And => "&&",
            BinaryOp::Eq => "==",
            BinaryOp::Ne => "!=",
            BinaryOp::Lt => "<",
            BinaryOp::Le => "<=",
            BinaryOp::Gt => ">",
            BinaryOp::Ge => ">=",
            BinaryOp::In => "in",
            BinaryOp::Add => "+",
            BinaryOp::Sub => "-",
            BinaryOp::Mul => "*",
            BinaryOp::Div => "/",
            BinaryOp::Rem => "%",
        }
    }

    /// Binding power: a higher value binds tighter. All binary operators are left associative.
    pub fn precedence(self) -> u8 {
        match self {
            BinaryOp::Coalesce => 1,
            BinaryOp::Or => 2,
            BinaryOp::And => 3,
            BinaryOp::Eq | BinaryOp::Ne => 4,
            BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge | BinaryOp::In => 5,
            BinaryOp::Add | BinaryOp::Sub => 6,
            BinaryOp::Mul | BinaryOp::Div | BinaryOp::Rem => 7,
        }
    }
}

/// Functions available in expressions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Builtin {
    /// `len(string | list) -> int`: characters (Unicode scalar values) or elements.
    Len,
    /// `lower(string) -> string`, Unicode lowercase.
    Lower,
    Upper,
    /// `trim(string) -> string`: removes leading and trailing white space.
    Trim,
    /// `contains(string, string) -> bool`.
    Contains,
    StartsWith,
    EndsWith,
    /// `now() -> datetime`, in UTC.
    Now,
    /// `today() -> date`, in UTC.
    Today,
    /// `abs(number) -> number`.
    Abs,
    /// `min(number, number) -> number`.
    Min,
    Max,
    /// `round(float) -> int`: half away from zero.
    Round,
}

impl Builtin {
    pub const ALL: [Builtin; 13] = [
        Builtin::Len,
        Builtin::Lower,
        Builtin::Upper,
        Builtin::Trim,
        Builtin::Contains,
        Builtin::StartsWith,
        Builtin::EndsWith,
        Builtin::Now,
        Builtin::Today,
        Builtin::Abs,
        Builtin::Min,
        Builtin::Max,
        Builtin::Round,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Builtin::Len => "len",
            Builtin::Lower => "lower",
            Builtin::Upper => "upper",
            Builtin::Trim => "trim",
            Builtin::Contains => "contains",
            Builtin::StartsWith => "starts_with",
            Builtin::EndsWith => "ends_with",
            Builtin::Now => "now",
            Builtin::Today => "today",
            Builtin::Abs => "abs",
            Builtin::Min => "min",
            Builtin::Max => "max",
            Builtin::Round => "round",
        }
    }

    pub fn from_name(name: &str) -> Option<Builtin> {
        Builtin::ALL.into_iter().find(|builtin| builtin.name() == name)
    }
}

impl Expr {
    pub fn new(kind: ExprKind, ty: Type) -> Expr {
        Expr { kind, ty }
    }

    pub fn var(name: impl Into<String>, ty: Type) -> Expr {
        Expr::new(ExprKind::Var(name.into()), ty)
    }

    pub fn member(object: Expr, field: impl Into<String>, ty: Type) -> Expr {
        Expr::new(ExprKind::Member { object: Box::new(object), field: field.into() }, ty)
    }

    pub fn binary(op: BinaryOp, left: Expr, right: Expr, ty: Type) -> Expr {
        Expr::new(ExprKind::Binary { op, left: Box::new(left), right: Box::new(right) }, ty)
    }

    fn precedence(&self) -> u8 {
        match &self.kind {
            ExprKind::Binary { op, .. } => op.precedence(),
            ExprKind::Unary { .. } => 8,
            _ => 9,
        }
    }

    fn write_operand(&self, f: &mut fmt::Formatter<'_>, parent: u8, right_side: bool) -> fmt::Result {
        let own = self.precedence();
        // Left associative: a right operand of equal precedence needs parentheses.
        if own < parent || (right_side && own == parent) { write!(f, "({self})") } else { write!(f, "{self}") }
    }
}

/// Canonical source text: the result parses back to the same expression.
impl fmt::Display for Expr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            ExprKind::Literal(literal) => write!(f, "{literal}"),
            ExprKind::Var(name) => f.write_str(name),
            ExprKind::Member { object, field } => {
                object.write_operand(f, 9, false)?;
                write!(f, ".{field}")
            }
            ExprKind::Unary { op, operand } => {
                f.write_str(match op {
                    UnaryOp::Not => "!",
                    UnaryOp::Neg => "-",
                })?;
                operand.write_operand(f, 8, false)
            }
            ExprKind::Binary { op, left, right } => {
                left.write_operand(f, op.precedence(), false)?;
                write!(f, " {} ", op.symbol())?;
                right.write_operand(f, op.precedence(), true)
            }
            ExprKind::Call { function, args } => {
                write!(f, "{}(", function.name())?;
                write_list(f, args)?;
                f.write_str(")")
            }
            ExprKind::List(items) => {
                f.write_str("[")?;
                write_list(f, items)?;
                f.write_str("]")
            }
        }
    }
}

fn write_list(f: &mut fmt::Formatter<'_>, items: &[Expr]) -> fmt::Result {
    for (index, item) in items.iter().enumerate() {
        if index > 0 {
            f.write_str(", ")?;
        }
        write!(f, "{item}")?;
    }
    Ok(())
}

impl fmt::Display for Literal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Literal::Null => f.write_str("null"),
            Literal::Bool(value) => write!(f, "{value}"),
            Literal::Int(value) => write!(f, "{value}"),
            Literal::Float(value) if value.fract() == 0.0 && value.is_finite() => write!(f, "{value:.1}"),
            Literal::Float(value) => write!(f, "{value}"),
            Literal::String(value) => {
                f.write_str("'")?;
                for character in value.chars() {
                    match character {
                        '\'' => f.write_str("\\'")?,
                        '\\' => f.write_str("\\\\")?,
                        '\n' => f.write_str("\\n")?,
                        '\t' => f.write_str("\\t")?,
                        other => write!(f, "{other}")?,
                    }
                }
                f.write_str("'")
            }
        }
    }
}

/// Serialised as `{ "source": "...", "type": "..." }`: readable in snapshots and in
/// `codabra inspect`, and enough for a reader that re-parses the source.
impl Serialize for Expr {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let mut state = serializer.serialize_struct("Expr", 2)?;
        state.serialize_field("source", &self.to_string())?;
        state.serialize_field("type", &self.ty)?;
        state.end()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn int(value: i64) -> Expr {
        Expr::new(ExprKind::Literal(Literal::Int(value)), Type::Int)
    }

    #[test]
    fn prints_minimal_parentheses() {
        let sum = Expr::binary(BinaryOp::Add, int(1), int(2), Type::Int);
        let product = Expr::binary(BinaryOp::Mul, sum.clone(), int(3), Type::Int);
        assert_eq!(product.to_string(), "(1 + 2) * 3");

        let difference = Expr::binary(BinaryOp::Sub, int(1), Expr::binary(BinaryOp::Sub, int(2), int(3), Type::Int), Type::Int);
        assert_eq!(difference.to_string(), "1 - (2 - 3)");

        let left = Expr::binary(BinaryOp::Sub, Expr::binary(BinaryOp::Sub, int(1), int(2), Type::Int), int(3), Type::Int);
        assert_eq!(left.to_string(), "1 - 2 - 3");
    }

    #[test]
    fn escapes_string_literals() {
        assert_eq!(Literal::String("it's\n".into()).to_string(), r"'it\'s\n'");
        assert_eq!(Literal::Float(2.0).to_string(), "2.0");
    }
}
