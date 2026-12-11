//! Lexer and parser of the expression language.
//!
//! ```text
//! expression := binary
//! binary     := unary (operator unary)*        precedence climbing, see BinaryOp::precedence
//! unary      := ("!" | "not" | "-") unary | postfix
//! postfix    := primary ("." identifier)*
//! primary    := literal | identifier | identifier "(" arguments ")" | "[" arguments "]" | "(" expression ")"
//! literal    := integer | decimal | 'string' | "string" | true | false | null
//! ```
//! `and`, `or` and `not` are accepted as spellings of `&&`, `||` and `!`.

use codabra_ir::{BinaryOp, Literal, UnaryOp};

/// An untyped expression, with the column where each node starts.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub kind: Ast,
    /// Column, counted in characters from 1.
    pub column: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Ast {
    Literal(Literal),
    Var(String),
    Member(Box<Node>, String),
    Unary(UnaryOp, Box<Node>),
    Binary(BinaryOp, Box<Node>, Box<Node>),
    Call(String, Vec<Node>),
    List(Vec<Node>),
}

impl Node {
    /// Whether the expression reads the variable `name`.
    pub fn uses(&self, name: &str) -> bool {
        match &self.kind {
            Ast::Literal(_) => false,
            Ast::Var(var) => var == name,
            Ast::Member(object, _) | Ast::Unary(_, object) => object.uses(name),
            Ast::Binary(_, left, right) => left.uses(name) || right.uses(name),
            Ast::Call(_, nodes) | Ast::List(nodes) => nodes.iter().any(|node| node.uses(name)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyntaxError {
    pub message: String,
    pub column: usize,
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Ident(String),
    Int(i64),
    Float(f64),
    Str(String),
    Symbol(&'static str),
    End,
}

const SYMBOLS: [&str; 22] =
    ["==", "!=", "<=", ">=", "&&", "||", "??", "<", ">", "!", "+", "-", "*", "/", "%", ".", ",", "(", ")", "[", "]", "="];

fn lex(source: &str) -> Result<Vec<(Token, usize)>, SyntaxError> {
    let characters: Vec<char> = source.chars().collect();
    let mut tokens = Vec::new();
    let mut index = 0;
    while index < characters.len() {
        let character = characters[index];
        let column = index + 1;
        if character.is_whitespace() {
            index += 1;
        } else if character.is_ascii_alphabetic() || character == '_' {
            let start = index;
            while index < characters.len() && (characters[index].is_ascii_alphanumeric() || characters[index] == '_') {
                index += 1;
            }
            tokens.push((Token::Ident(characters[start..index].iter().collect()), column));
        } else if character.is_ascii_digit() {
            let start = index;
            while index < characters.len() && (characters[index].is_ascii_digit() || characters[index] == '_') {
                index += 1;
            }
            let is_float = index + 1 < characters.len() && characters[index] == '.' && characters[index + 1].is_ascii_digit();
            if is_float {
                index += 1;
                while index < characters.len() && (characters[index].is_ascii_digit() || characters[index] == '_') {
                    index += 1;
                }
            }
            let text: String = characters[start..index].iter().filter(|character| **character != '_').collect();
            let token = if is_float {
                text.parse().map(Token::Float).map_err(|_| SyntaxError { message: format!("invalid number `{text}`"), column })?
            } else {
                text.parse().map(Token::Int).map_err(|_| SyntaxError { message: format!("integer `{text}` is too large"), column })?
            };
            tokens.push((token, column));
        } else if character == '\'' || character == '"' {
            let quote = character;
            index += 1;
            let mut value = String::new();
            loop {
                let Some(&next) = characters.get(index) else {
                    return Err(SyntaxError { message: "unterminated string".into(), column });
                };
                index += 1;
                match next {
                    '\\' => {
                        let escaped = characters.get(index).copied();
                        index += 1;
                        match escaped {
                            Some('n') => value.push('\n'),
                            Some('t') => value.push('\t'),
                            Some(other @ ('\\' | '\'' | '"')) => value.push(other),
                            _ => return Err(SyntaxError { message: "unknown escape sequence".into(), column: index }),
                        }
                    }
                    _ if next == quote => break,
                    other => value.push(other),
                }
            }
            tokens.push((Token::Str(value), column));
        } else {
            let rest: String = characters[index..characters.len().min(index + 2)].iter().collect();
            let Some(symbol) = SYMBOLS.iter().find(|symbol| rest.starts_with(**symbol)) else {
                return Err(SyntaxError { message: format!("unexpected character `{character}`"), column });
            };
            if *symbol == "=" {
                return Err(SyntaxError { message: "`=` is not an operator: compare with `==`".into(), column });
            }
            index += symbol.chars().count();
            tokens.push((Token::Symbol(symbol), column));
        }
    }
    tokens.push((Token::End, characters.len() + 1));
    Ok(tokens)
}

/// Parses an expression.
pub fn parse(source: &str) -> Result<Node, SyntaxError> {
    let tokens = lex(source)?;
    let mut parser = Parser { tokens, position: 0 };
    if matches!(parser.peek(), Token::End) {
        return Err(SyntaxError { message: "expected an expression".into(), column: 1 });
    }
    let node = parser.expression(0)?;
    match parser.peek() {
        Token::End => Ok(node),
        _ => Err(parser.unexpected("an operator or the end of the expression")),
    }
}

struct Parser {
    tokens: Vec<(Token, usize)>,
    position: usize,
}

impl Parser {
    fn peek(&self) -> &Token {
        &self.tokens[self.position].0
    }

    fn column(&self) -> usize {
        self.tokens[self.position].1
    }

    fn advance(&mut self) -> (Token, usize) {
        let token = self.tokens[self.position].clone();
        if self.position + 1 < self.tokens.len() {
            self.position += 1;
        }
        token
    }

    fn unexpected(&self, expected: &str) -> SyntaxError {
        let found = match self.peek() {
            Token::Ident(name) => format!("`{name}`"),
            Token::Int(value) => format!("`{value}`"),
            Token::Float(value) => format!("`{value}`"),
            Token::Str(_) => "a string".into(),
            Token::Symbol(symbol) => format!("`{symbol}`"),
            Token::End => "the end of the expression".into(),
        };
        SyntaxError { message: format!("expected {expected}, found {found}"), column: self.column() }
    }

    fn expect(&mut self, symbol: &'static str) -> Result<(), SyntaxError> {
        if *self.peek() == Token::Symbol(symbol) {
            self.advance();
            Ok(())
        } else {
            Err(self.unexpected(&format!("`{symbol}`")))
        }
    }

    fn binary_operator(&self) -> Option<BinaryOp> {
        Some(match self.peek() {
            Token::Symbol("??") => BinaryOp::Coalesce,
            Token::Symbol("||") => BinaryOp::Or,
            Token::Ident(word) if word == "or" => BinaryOp::Or,
            Token::Symbol("&&") => BinaryOp::And,
            Token::Ident(word) if word == "and" => BinaryOp::And,
            Token::Symbol("==") => BinaryOp::Eq,
            Token::Symbol("!=") => BinaryOp::Ne,
            Token::Symbol("<") => BinaryOp::Lt,
            Token::Symbol("<=") => BinaryOp::Le,
            Token::Symbol(">") => BinaryOp::Gt,
            Token::Symbol(">=") => BinaryOp::Ge,
            Token::Ident(word) if word == "in" => BinaryOp::In,
            Token::Symbol("+") => BinaryOp::Add,
            Token::Symbol("-") => BinaryOp::Sub,
            Token::Symbol("*") => BinaryOp::Mul,
            Token::Symbol("/") => BinaryOp::Div,
            Token::Symbol("%") => BinaryOp::Rem,
            _ => return None,
        })
    }

    fn expression(&mut self, minimum: u8) -> Result<Node, SyntaxError> {
        let mut left = self.unary()?;
        while let Some(op) = self.binary_operator() {
            if op.precedence() < minimum {
                break;
            }
            let column = self.column();
            self.advance();
            let right = self.expression(op.precedence() + 1)?;
            left = Node { kind: Ast::Binary(op, Box::new(left), Box::new(right)), column };
        }
        Ok(left)
    }

    fn unary(&mut self) -> Result<Node, SyntaxError> {
        let column = self.column();
        let op = match self.peek() {
            Token::Symbol("!") => UnaryOp::Not,
            Token::Ident(word) if word == "not" => UnaryOp::Not,
            Token::Symbol("-") => UnaryOp::Neg,
            _ => return self.postfix(),
        };
        self.advance();
        let operand = self.unary()?;
        // `-3` is a literal, not a negation of 3: it keeps the type and the printing simple.
        if op == UnaryOp::Neg {
            match operand.kind {
                Ast::Literal(Literal::Int(value)) => return Ok(Node { kind: Ast::Literal(Literal::Int(-value)), column }),
                Ast::Literal(Literal::Float(value)) => return Ok(Node { kind: Ast::Literal(Literal::Float(-value)), column }),
                _ => {}
            }
        }
        Ok(Node { kind: Ast::Unary(op, Box::new(operand)), column })
    }

    fn postfix(&mut self) -> Result<Node, SyntaxError> {
        let mut node = self.primary()?;
        while *self.peek() == Token::Symbol(".") {
            self.advance();
            let column = self.column();
            match self.advance() {
                (Token::Ident(field), _) => {
                    let start = node.column;
                    node = Node { kind: Ast::Member(Box::new(node), field), column: start };
                }
                _ => return Err(SyntaxError { message: "expected a field name after `.`".into(), column }),
            }
        }
        Ok(node)
    }

    fn primary(&mut self) -> Result<Node, SyntaxError> {
        let column = self.column();
        let kind = match self.peek().clone() {
            Token::Int(value) => {
                self.advance();
                Ast::Literal(Literal::Int(value))
            }
            Token::Float(value) => {
                self.advance();
                Ast::Literal(Literal::Float(value))
            }
            Token::Str(value) => {
                self.advance();
                Ast::Literal(Literal::String(value))
            }
            Token::Ident(name) => {
                self.advance();
                match name.as_str() {
                    "true" => Ast::Literal(Literal::Bool(true)),
                    "false" => Ast::Literal(Literal::Bool(false)),
                    "null" => Ast::Literal(Literal::Null),
                    "and" | "or" | "not" | "in" => {
                        return Err(SyntaxError { message: format!("`{name}` is an operator, not a value"), column });
                    }
                    _ if *self.peek() == Token::Symbol("(") => {
                        self.advance();
                        Ast::Call(name, self.arguments(")")?)
                    }
                    _ => Ast::Var(name),
                }
            }
            Token::Symbol("[") => {
                self.advance();
                Ast::List(self.arguments("]")?)
            }
            Token::Symbol("(") => {
                self.advance();
                let inner = self.expression(0)?;
                self.expect(")")?;
                return Ok(inner);
            }
            _ => return Err(self.unexpected("a value")),
        };
        Ok(Node { kind, column })
    }

    fn arguments(&mut self, close: &'static str) -> Result<Vec<Node>, SyntaxError> {
        let mut arguments = Vec::new();
        if *self.peek() == Token::Symbol(close) {
            self.advance();
            return Ok(arguments);
        }
        loop {
            arguments.push(self.expression(0)?);
            if *self.peek() == Token::Symbol(",") {
                self.advance();
            } else {
                self.expect(close)?;
                return Ok(arguments);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shape(node: &Node) -> String {
        match &node.kind {
            Ast::Literal(literal) => literal.to_string(),
            Ast::Var(name) => name.clone(),
            Ast::Member(object, field) => format!("{}.{field}", shape(object)),
            Ast::Unary(op, operand) => format!("({op:?} {})", shape(operand)),
            Ast::Binary(op, left, right) => format!("({} {} {})", shape(left), op.symbol(), shape(right)),
            Ast::Call(name, args) => format!("{name}({})", args.iter().map(shape).collect::<Vec<_>>().join(", ")),
            Ast::List(items) => format!("[{}]", items.iter().map(shape).collect::<Vec<_>>().join(", ")),
        }
    }

    fn parsed(source: &str) -> String {
        shape(&parse(source).unwrap())
    }

    #[test]
    fn respects_precedence_and_associativity() {
        assert_eq!(parsed("a + b * c"), "(a + (b * c))");
        assert_eq!(parsed("a - b - c"), "((a - b) - c)");
        assert_eq!(parsed("a or b and not c"), "(a || (b && (Not c)))");
        assert_eq!(parsed("x ?? 1 + 2"), "(x ?? (1 + 2))");
        assert_eq!(parsed("user.role in ['admin', \"owner\"]"), "(user.role in ['admin', 'owner'])");
        assert_eq!(parsed("len(trim(name)) >= 3 && -x < -2.5"), "((len(trim(name)) >= 3) && ((Neg x) < -2.5))");
    }

    #[test]
    fn reports_errors_with_columns() {
        assert_eq!(parse("a = b").unwrap_err(), SyntaxError { message: "`=` is not an operator: compare with `==`".into(), column: 3 });
        assert_eq!(parse("a +").unwrap_err().column, 4);
        assert_eq!(parse("'open").unwrap_err().message, "unterminated string");
        assert_eq!(parse("").unwrap_err().message, "expected an expression");
        assert_eq!(parse("f(a b)").unwrap_err().message, "expected `)`, found `b`");
        assert_eq!(parse("a b").unwrap_err().message, "expected an operator or the end of the expression, found `b`");
    }
}
