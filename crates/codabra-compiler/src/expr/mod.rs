//! The expression language: syntax and types.

pub mod check;
pub mod syntax;

pub use check::{Env, Scope, TypeError, assignable, check, non_null_when};
pub use syntax::{SyntaxError, parse};

/// An expression error, located by column in its source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExprError {
    pub message: String,
    pub column: usize,
    pub help: Option<String>,
}

impl From<SyntaxError> for ExprError {
    fn from(error: SyntaxError) -> ExprError {
        ExprError { message: error.message, column: error.column, help: None }
    }
}

impl From<TypeError> for ExprError {
    fn from(error: TypeError) -> ExprError {
        ExprError { message: error.message, column: error.column, help: error.help }
    }
}

/// Parses and types `source`.
pub fn compile(source: &str, env: &Env<'_>) -> Result<codabra_ir::Expr, ExprError> {
    let node = parse(source)?;
    Ok(check(&node, env)?)
}
