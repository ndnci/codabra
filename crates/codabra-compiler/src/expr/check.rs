//! Type checking: untyped syntax to typed [`codabra_ir::Expr`].

// cspell:ignore lenght emial titel

use codabra_ir::{BinaryOp, Builtin, Enum, Expr, ExprKind, Literal, Model, Relation, Type, UnaryOp};
use indexmap::IndexMap;

use super::syntax::{Ast, Node};
use crate::suggest::did_you_mean;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeError {
    pub message: String,
    pub column: usize,
    pub help: Option<String>,
}

fn error(node: &Node, message: impl Into<String>) -> TypeError {
    TypeError { message: message.into(), column: node.column, help: None }
}

/// Names visible to an expression, innermost block last.
#[derive(Debug, Clone, Default)]
pub struct Scope {
    frames: Vec<IndexMap<String, Type>>,
}

impl Scope {
    pub fn new() -> Scope {
        Scope { frames: vec![IndexMap::new()] }
    }

    pub fn define(&mut self, name: impl Into<String>, ty: Type) {
        if let Some(frame) = self.frames.last_mut() {
            frame.insert(name.into(), ty);
        }
    }

    pub fn get(&self, name: &str) -> Option<&Type> {
        self.frames.iter().rev().find_map(|frame| frame.get(name))
    }

    pub fn push(&mut self) {
        self.frames.push(IndexMap::new());
    }

    pub fn pop(&mut self) {
        self.frames.pop();
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.frames.iter().flat_map(|frame| frame.keys().map(String::as_str))
    }
}

/// What an expression can refer to.
#[derive(Debug, Clone, Copy)]
pub struct Env<'a> {
    pub models: &'a [Model],
    pub enums: &'a [Enum],
    pub scope: &'a Scope,
}

impl Env<'_> {
    fn model(&self, name: &str) -> Option<&Model> {
        self.models.iter().find(|model| model.name == name)
    }

    fn enum_values(&self, name: &str) -> Option<&[String]> {
        self.enums.iter().find(|enumeration| enumeration.name == name).map(|enumeration| enumeration.values.as_slice())
    }
}

pub fn check(node: &Node, env: &Env<'_>) -> Result<Expr, TypeError> {
    match &node.kind {
        Ast::Literal(literal) => {
            let ty = match literal {
                Literal::Null => Type::Null,
                Literal::Bool(_) => Type::Bool,
                Literal::Int(_) => Type::Int,
                Literal::Float(_) => Type::Float,
                Literal::String(_) => Type::String,
            };
            Ok(Expr::new(ExprKind::Literal(literal.clone()), ty))
        }
        Ast::Var(name) => match env.scope.get(name) {
            Some(ty) => Ok(Expr::var(name, ty.clone())),
            None => Err(TypeError {
                message: format!("unknown name `{name}`"),
                column: node.column,
                help: did_you_mean(name, env.scope.names()).or_else(|| hint_for_unknown(name)),
            }),
        },
        Ast::Member(object, field) => member(node, object, field, env),
        Ast::Unary(op, operand) => {
            let operand = check(operand, env)?;
            let ty = match op {
                UnaryOp::Not if operand.ty == Type::Bool => Type::Bool,
                UnaryOp::Not => return Err(error(node, format!("`!` needs a bool, found {}", operand.ty))),
                UnaryOp::Neg if operand.ty.is_numeric() => operand.ty.clone(),
                UnaryOp::Neg => return Err(error(node, format!("`-` needs a number, found {}", operand.ty))),
            };
            Ok(Expr::new(ExprKind::Unary { op: *op, operand: Box::new(operand) }, ty))
        }
        Ast::Binary(op, left, right) => binary(node, *op, left, right, env),
        Ast::Call(name, args) => call(node, name, args, env),
        Ast::List(items) => {
            let items = items.iter().map(|item| check(item, env)).collect::<Result<Vec<_>, _>>()?;
            let Some(first) = items.first() else {
                return Err(error(node, "an empty list has no type"));
            };
            let mut element = first.ty.clone();
            for item in &items[1..] {
                element = match unify(&element, &item.ty) {
                    Some(ty) => ty,
                    None => return Err(error(node, format!("list elements have different types: {element} and {}", item.ty))),
                };
            }
            if element == Type::Null {
                return Err(error(node, "a list of nulls has no type"));
            }
            Ok(Expr::new(ExprKind::List(items), Type::list(element)))
        }
    }
}

fn hint_for_unknown(name: &str) -> Option<String> {
    match name {
        "user" => Some("`user` exists only when the project has authentication (an `auth` section or the `auth` feature)".into()),
        "resource" => Some("`resource` is not available in a rule that allows `create`".into()),
        _ if name.chars().next().is_some_and(char::is_lowercase) => Some(format!("a text value is written in quotes: '{name}'")),
        _ => None,
    }
}

fn member(node: &Node, object: &Node, field: &str, env: &Env<'_>) -> Result<Expr, TypeError> {
    let object = check(object, env)?;
    let Type::Model(model_name) = object.ty.non_null() else {
        return Err(error(node, format!("`{object}` is a {}, which has no fields", object.ty)));
    };
    let Some(model) = env.model(model_name) else {
        return Err(error(node, format!("unknown model `{model_name}`")));
    };
    let Some(definition) = model.field(field) else {
        return Err(TypeError {
            message: format!("{model_name} has no field `{field}`"),
            column: node.column,
            help: did_you_mean(field, model.fields.iter().map(|field| field.name.as_str())),
        });
    };
    if definition.ty == Type::Password {
        return Err(error(node, format!("`{field}` is a password: it can be written, never read")));
    }
    if matches!(definition.relation, Some(Relation::HasMany { .. } | Relation::ManyToMany { .. })) {
        return Err(error(node, format!("`{field}` is a list of related records; expressions cannot read it yet")));
    }
    let mut ty = definition.value_type();
    if object.ty.is_optional() {
        ty = Type::optional(ty);
    }
    Ok(Expr::member(object, field, ty))
}

/// The common type of two values for lists and comparisons.
fn unify(a: &Type, b: &Type) -> Option<Type> {
    if a == b {
        return Some(a.clone());
    }
    match (a, b) {
        (Type::Null, other) | (other, Type::Null) => Some(Type::optional(other.clone())),
        (Type::Optional(inner), other) | (other, Type::Optional(inner)) => unify(inner, other).map(Type::optional),
        (Type::Int, Type::Float) | (Type::Float, Type::Int) => Some(Type::Float),
        (Type::String, Type::Text) | (Type::Text, Type::String) => Some(Type::Text),
        _ => None,
    }
}

/// A string literal that is valid where a `target` value is expected.
fn literal_fits(expr: &Expr, target: &Type, env: &Env<'_>) -> Result<bool, String> {
    let ExprKind::Literal(Literal::String(value)) = &expr.kind else { return Ok(false) };
    match target.non_null() {
        Type::Enum(name) => match env.enum_values(name) {
            Some(values) if values.iter().any(|allowed| allowed == value) => Ok(true),
            Some(values) => Err(format!("'{value}' is not a value of {name} ({})", values.join(", "))),
            None => Ok(false),
        },
        Type::Uuid if is_uuid(value) => Ok(true),
        Type::Uuid => Err(format!("'{value}' is not a UUID")),
        Type::Date if is_date(value) => Ok(true),
        Type::Date => Err(format!("'{value}' is not a date (YYYY-MM-DD)")),
        Type::DateTime if is_datetime(value) => Ok(true),
        Type::DateTime => Err(format!("'{value}' is not a date and time (RFC 3339, such as 2025-01-31T12:00:00Z)")),
        _ => Ok(false),
    }
}

/// Whether a value of `expr` can be stored where a `target` is expected (a field, a parameter,
/// a return value). Returns the reason when it cannot.
pub fn assignable(expr: &Expr, target: &Type, env: &Env<'_>) -> Result<(), String> {
    if literal_fits(expr, target, env)? {
        return Ok(());
    }
    if fits(&expr.ty, target) {
        return Ok(());
    }
    if expr.ty.is_optional() && !target.is_optional() && fits(expr.ty.non_null(), target) {
        return Err(format!("expected {target}, found {} which may be null: give a fallback with `??`", expr.ty));
    }
    Err(format!("expected {target}, found {}", expr.ty))
}

fn fits(source: &Type, target: &Type) -> bool {
    if source == target {
        return true;
    }
    match (source, target) {
        (Type::Null, Type::Optional(_)) => true,
        (source, Type::Optional(inner)) => fits(source.non_null(), inner),
        (Type::Int, Type::Float) => true,
        (Type::String | Type::Text, Type::String | Type::Text | Type::Password) => true,
        (Type::List(source), Type::List(target)) => fits(source, target),
        _ => false,
    }
}

fn comparable(left: &Expr, right: &Expr, env: &Env<'_>) -> Result<bool, String> {
    if literal_fits(right, &left.ty, env)? || literal_fits(left, &right.ty, env)? {
        return Ok(true);
    }
    Ok(unify(&left.ty, &right.ty).is_some())
}

/// Variables that are not null when `condition` evaluates to `outcome`: `x != null` is true,
/// `x == null` is false, and the same through `and`, `or` and `not`.
pub fn non_null_when(condition: &Expr, outcome: bool) -> Vec<&str> {
    match &condition.kind {
        ExprKind::Binary { op: op @ (BinaryOp::Eq | BinaryOp::Ne), left, right } if (*op == BinaryOp::Ne) == outcome => {
            match (&left.kind, &right.kind) {
                (ExprKind::Var(name), ExprKind::Literal(Literal::Null)) | (ExprKind::Literal(Literal::Null), ExprKind::Var(name)) => {
                    vec![name.as_str()]
                }
                _ => Vec::new(),
            }
        }
        ExprKind::Binary { op: BinaryOp::And, left, right } if outcome => {
            let mut names = non_null_when(left, true);
            names.extend(non_null_when(right, true));
            names
        }
        ExprKind::Binary { op: BinaryOp::Or, left, right } if !outcome => {
            let mut names = non_null_when(left, false);
            names.extend(non_null_when(right, false));
            names
        }
        ExprKind::Unary { op: UnaryOp::Not, operand } => non_null_when(operand, !outcome),
        _ => Vec::new(),
    }
}

/// A copy of `scope` where `names` are not null.
pub fn narrowed(scope: &Scope, names: &[&str]) -> Scope {
    let mut scope = scope.clone();
    scope.push();
    for name in names {
        if let Some(ty) = scope.get(name).filter(|ty| ty.is_optional()).map(|ty| ty.non_null().clone()) {
            scope.define(*name, ty);
        }
    }
    scope
}

fn binary(node: &Node, op: BinaryOp, left: &Node, right: &Node, env: &Env<'_>) -> Result<Expr, TypeError> {
    let left = check(left, env)?;
    // `x != null and f(x)`: the right operand runs only when the left one lets it.
    let names = match op {
        BinaryOp::And => non_null_when(&left, true),
        BinaryOp::Or => non_null_when(&left, false),
        _ => Vec::new(),
    };
    let right = if names.is_empty() {
        check(right, env)?
    } else {
        let scope = narrowed(env.scope, &names);
        check(right, &Env { scope: &scope, ..*env })?
    };
    let mismatch = |what: &str| error(node, format!("`{}` {what}: found {} and {}", op.symbol(), left.ty, right.ty));
    let nullable = |side: &Expr| TypeError {
        message: format!("`{side}` may be null, and `{}` needs a value", op.symbol()),
        column: node.column,
        help: Some(format!("give a fallback: `({side} ?? ...)`")),
    };
    let ty = match op {
        BinaryOp::And | BinaryOp::Or => {
            if left.ty != Type::Bool || right.ty != Type::Bool {
                return Err(mismatch("needs two bools"));
            }
            Type::Bool
        }
        BinaryOp::Eq | BinaryOp::Ne => match comparable(&left, &right, env) {
            Ok(true) => Type::Bool,
            Ok(false) => return Err(mismatch("compares values of the same type")),
            Err(reason) => return Err(error(node, reason)),
        },
        BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge => {
            for side in [&left, &right] {
                if side.ty.is_optional() {
                    return Err(nullable(side));
                }
            }
            let literal = |literal: &Expr, other: &Expr| -> Result<bool, TypeError> {
                Ok(other.ty.is_ordered() && literal_fits(literal, &other.ty, env).map_err(|reason| error(node, reason))?)
            };
            let ordered = match (&left.ty, &right.ty) {
                (a, b) if a.is_numeric() && b.is_numeric() => true,
                (a, b) if a.is_textual() && b.is_textual() => true,
                (a, b) if a == b && a.is_ordered() => true,
                _ => literal(&right, &left)? || literal(&left, &right)?,
            };
            if !ordered {
                return Err(mismatch("compares two numbers, two texts, two dates or two instants"));
            }
            Type::Bool
        }
        BinaryOp::In => {
            let Type::List(element) = &right.ty else {
                return Err(error(node, format!("the right side of `in` must be a list, found {}", right.ty)));
            };
            let element_expr = Expr::new(ExprKind::Var(String::new()), (**element).clone());
            let fits_element = if let ExprKind::List(items) = &right.kind {
                items.iter().all(|item| comparable(&left, item, env).unwrap_or(false))
            } else {
                comparable(&left, &element_expr, env).unwrap_or(false)
            };
            if !fits_element {
                return Err(mismatch("needs a value and a list of the same type"));
            }
            Type::Bool
        }
        BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Rem => {
            for side in [&left, &right] {
                if side.ty.is_optional() {
                    return Err(nullable(side));
                }
            }
            match (&left.ty, &right.ty) {
                (Type::Int, Type::Int) => Type::Int,
                (a, b) if a.is_numeric() && b.is_numeric() => Type::Float,
                (a, b) if op == BinaryOp::Add && a.is_textual() && b.is_textual() => {
                    if *a == Type::Text || *b == Type::Text {
                        Type::Text
                    } else {
                        Type::String
                    }
                }
                _ if op == BinaryOp::Add => return Err(mismatch("adds two numbers or joins two texts")),
                _ => return Err(mismatch("needs two numbers")),
            }
        }
        BinaryOp::Coalesce => {
            if !left.ty.is_optional() {
                return Err(error(node, format!("`{left}` is never null, so `??` has no effect")));
            }
            if left.ty == Type::Null {
                return Err(error(node, "the left side of `??` is always null"));
            }
            let inner = left.ty.non_null().clone();
            if literal_fits(&right, &inner, env).map_err(|reason| error(node, reason))? {
                inner
            } else {
                match unify(&inner, &right.ty) {
                    Some(ty) => ty,
                    None => return Err(mismatch("needs a fallback of the same type")),
                }
            }
        }
    };
    Ok(Expr::binary(op, left, right, ty))
}

fn call(node: &Node, name: &str, args: &[Node], env: &Env<'_>) -> Result<Expr, TypeError> {
    let Some(function) = Builtin::from_name(name) else {
        return Err(TypeError {
            message: format!("unknown function `{name}`"),
            column: node.column,
            help: did_you_mean(name, Builtin::ALL.iter().map(|builtin| builtin.name())),
        });
    };
    let args = args.iter().map(|arg| check(arg, env)).collect::<Result<Vec<_>, _>>()?;
    let arity = match function {
        Builtin::Now | Builtin::Today => 0,
        Builtin::Len | Builtin::Lower | Builtin::Upper | Builtin::Trim | Builtin::Abs | Builtin::Round => 1,
        Builtin::Contains | Builtin::StartsWith | Builtin::EndsWith | Builtin::Min | Builtin::Max => 2,
    };
    if args.len() != arity {
        return Err(error(node, format!("`{name}` takes {arity} argument(s), found {}", args.len())));
    }
    let bad = |index: usize, expected: &str| {
        error(node, format!("argument {} of `{name}` must be {expected}, found {}", index + 1, args[index].ty))
    };
    let ty = match function {
        Builtin::Now => Type::DateTime,
        Builtin::Today => Type::Date,
        Builtin::Len => match &args[0].ty {
            ty if ty.is_textual() => Type::Int,
            Type::List(_) => Type::Int,
            _ => return Err(bad(0, "a text or a list")),
        },
        Builtin::Lower | Builtin::Upper | Builtin::Trim => {
            if !args[0].ty.is_textual() {
                return Err(bad(0, "a text"));
            }
            args[0].ty.clone()
        }
        Builtin::Contains | Builtin::StartsWith | Builtin::EndsWith => {
            if let Some(index) = args.iter().position(|arg| !arg.ty.is_textual()) {
                return Err(bad(index, "a text"));
            }
            Type::Bool
        }
        Builtin::Abs => {
            if !args[0].ty.is_numeric() {
                return Err(bad(0, "a number"));
            }
            args[0].ty.clone()
        }
        Builtin::Round => {
            if !args[0].ty.is_numeric() {
                return Err(bad(0, "a number"));
            }
            Type::Int
        }
        Builtin::Min | Builtin::Max => {
            if let Some(index) = args.iter().position(|arg| !arg.ty.is_numeric()) {
                return Err(bad(index, "a number"));
            }
            if args[0].ty == Type::Int && args[1].ty == Type::Int { Type::Int } else { Type::Float }
        }
    };
    Ok(Expr::new(ExprKind::Call { function, args }, ty))
}

pub fn is_uuid(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 36
        && bytes.iter().enumerate().all(|(index, byte)| match index {
            8 | 13 | 18 | 23 => *byte == b'-',
            _ => byte.is_ascii_hexdigit(),
        })
}

pub fn is_date(value: &str) -> bool {
    let parts: Vec<&str> = value.split('-').collect();
    let [year, month, day] = parts.as_slice() else { return false };
    let numbers = |text: &str, length: usize| text.len() == length && text.bytes().all(|byte| byte.is_ascii_digit());
    if !(numbers(year, 4) && numbers(month, 2) && numbers(day, 2)) {
        return false;
    }
    let (month, day): (u32, u32) = (month.parse().unwrap_or(0), day.parse().unwrap_or(0));
    (1..=12).contains(&month) && (1..=31).contains(&day)
}

pub fn is_datetime(value: &str) -> bool {
    let Some((date, time)) = value.split_once(['T', 't']) else { return false };
    if !is_date(date) {
        return false;
    }
    let (clock, zone) = if let Some(clock) = time.strip_suffix(['Z', 'z']) {
        (clock, "")
    } else if let Some(index) = time.rfind(['+', '-']) {
        (&time[..index], &time[index + 1..])
    } else {
        return false;
    };
    let clock = clock.split('.').next().unwrap_or_default();
    let valid_clock = clock.len() == 8
        && clock.bytes().enumerate().all(|(index, byte)| if index == 2 || index == 5 { byte == b':' } else { byte.is_ascii_digit() });
    let valid_zone = zone.is_empty() || (zone.len() == 5 && zone.as_bytes()[2] == b':');
    valid_clock && valid_zone
}

#[cfg(test)]
mod tests {
    use codabra_ir::{Field, Visibility};

    use super::super::syntax::parse;
    use super::*;

    fn field(name: &str, ty: Type) -> Field {
        Field {
            name: name.into(),
            ty,
            optional: false,
            unique: false,
            default: None,
            generated: None,
            relation: None,
            visibility: Visibility::Public,
            rules: vec![],
            description: None,
        }
    }

    fn fixtures() -> (Vec<Model>, Vec<Enum>) {
        let mut nickname = field("nickname", Type::String);
        nickname.optional = true;
        let mut author = field("author", Type::Model("Account".into()));
        author.relation = Some(Relation::BelongsTo { model: "Account".into() });
        let account = Model {
            name: "Account".into(),
            table: "accounts".into(),
            fields: vec![field("id", Type::Uuid), field("role", Type::Enum("Role".into())), nickname, field("password", Type::Password)],
            owner: None,
            description: None,
        };
        let post = Model {
            name: "Post".into(),
            table: "posts".into(),
            fields: vec![field("id", Type::Uuid), author, field("views", Type::Int)],
            owner: None,
            description: None,
        };
        (vec![account, post], vec![Enum { name: "Role".into(), values: vec!["member".into(), "admin".into()] }])
    }

    fn typed(source: &str) -> Result<String, String> {
        let (models, enums) = fixtures();
        let mut scope = Scope::new();
        scope.define("user", Type::optional(Type::Model("Account".into())));
        scope.define("resource", Type::Model("Post".into()));
        scope.define("count", Type::Int);
        scope.define("name", Type::String);
        let env = Env { models: &models, enums: &enums, scope: &scope };
        let node = parse(source).map_err(|error| error.message)?;
        check(&node, &env).map(|expr| format!("{expr} : {}", expr.ty)).map_err(|error| error.message)
    }

    #[test]
    fn types_member_access_and_relations() {
        assert_eq!(typed("user.role == 'admin'"), Ok("user.role == 'admin' : bool".into()));
        assert_eq!(typed("resource.author == user.id"), Ok("resource.author == user.id : bool".into()));
        assert_eq!(typed("user.nickname ?? name"), Ok("user.nickname ?? name : string".into()));
        assert_eq!(typed("user.role == 'owner'"), Err("'owner' is not a value of Role (member, admin)".into()));
        assert_eq!(typed("user.password"), Err("`password` is a password: it can be written, never read".into()));
        assert_eq!(typed("resource.titel"), Err("Post has no field `titel`".into()));
        assert_eq!(typed("count.value"), Err("`count` is a int, which has no fields".into()));
    }

    #[test]
    fn types_arithmetic_and_calls() {
        assert_eq!(typed("count / 2"), Ok("count / 2 : int".into()));
        assert_eq!(typed("count * 1.5"), Ok("count * 1.5 : float".into()));
        assert_eq!(typed("name + '!'"), Ok("name + '!' : string".into()));
        assert_eq!(typed("len(trim(name)) > 2"), Ok("len(trim(name)) > 2 : bool".into()));
        assert_eq!(typed("count in [1, 2.5]"), Ok("count in [1, 2.5] : bool".into()));
        assert_eq!(typed("name + 1"), Err("`+` adds two numbers or joins two texts: found string and int".into()));
        assert_eq!(typed("lenght(name)"), Err("unknown function `lenght`".into()));
        assert_eq!(typed("now() > '2025-01-01T00:00:00Z'"), Ok("now() > '2025-01-01T00:00:00Z' : bool".into()));
    }

    #[test]
    fn rejects_null_where_a_value_is_needed() {
        assert!(typed("user.nickname + 'x'").unwrap_err().contains("may be null"));
        assert!(typed("count ?? 1").unwrap_err().contains("never null"));
        assert_eq!(typed("user == null"), Ok("user == null : bool".into()));
        assert!(typed("emial").unwrap_err().contains("unknown name `emial`"));
    }

    #[test]
    fn validates_formats_of_text_values() {
        assert!(is_uuid("123e4567-e89b-12d3-a456-426614174000"));
        assert!(!is_uuid("123e4567e89b12d3a456426614174000"));
        assert!(is_date("2025-02-28"));
        assert!(!is_date("2025-13-01"));
        assert!(is_datetime("2025-02-28T10:00:00Z"));
        assert!(is_datetime("2025-02-28T10:00:00.250+02:00"));
        assert!(!is_datetime("2025-02-28 10:00"));
    }
}
