//! Renders a pack's files.

use std::collections::BTreeSet;
use std::sync::Arc;

use indexmap::IndexMap;
use minijinja::value::Serde;
use minijinja::{AutoEscape, Environment, Error, ErrorKind, UndefinedBehavior, Value as Jinja};
use serde_json::Value;

use codabra_ir::{Type, http, naming};

use crate::EngineError;
use crate::names::Names;
use crate::pack::{Owner, Pack};

/// A file produced by a pack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderedFile {
    /// Relative to the target's output directory, with `/` separators.
    pub path: String,
    pub content: String,
    pub owner: Owner,
}

/// Renders every file of `pack` for the context `context` (see [`crate::context::build`]).
pub fn render(pack: &Pack, context: &Value) -> Result<Vec<RenderedFile>, EngineError> {
    let env = environment(pack)?;
    let base = Jinja::from(Serde(context));
    let mut files = Vec::new();
    let mut seen = BTreeSet::new();
    for rule in &pack.manifest.files {
        let items: Vec<Option<(&str, &Value)>> = match rule.each {
            None => vec![None],
            Some(each) => {
                let (key, list) = each.names();
                context["app"][list].as_array().map(|items| items.iter().map(|item| Some((key, item))).collect()).unwrap_or_default()
            }
        };
        for item in items {
            let ctx = match item {
                Some((key, item)) => {
                    let mut map = context.as_object().cloned().unwrap_or_default();
                    map.insert(key.to_owned(), item.clone());
                    map.insert("item".to_owned(), item.clone());
                    Jinja::from(Serde(Value::Object(map)))
                }
                None => base.clone(),
            };
            let template_error =
                |error: Error| EngineError::Template { pack: pack.name().into(), file: rule.source.clone(), message: describe(&error) };
            if let Some(when) = &rule.when {
                let expression = env.compile_expression(when).map_err(template_error)?;
                if !expression.eval(&ctx).map_err(template_error)?.is_true() {
                    continue;
                }
            }
            let path = env.render_str(&rule.path, &ctx).map_err(template_error)?;
            let path = check_path(&path).ok_or_else(|| EngineError::Template {
                pack: pack.name().into(),
                file: rule.source.clone(),
                message: format!("`{path}` is not a relative path inside the output directory"),
            })?;
            if !seen.insert(path.clone()) {
                return Err(EngineError::Template {
                    pack: pack.name().into(),
                    file: rule.source.clone(),
                    message: format!("`{path}` is written twice"),
                });
            }
            let content = if rule.source.ends_with(".j2") {
                let template = env.get_template(&rule.source).map_err(template_error)?;
                normalize(&template.render(&ctx).map_err(template_error)?, pack.manifest.output.collapse_blank_lines)
            } else {
                pack.templates[&rule.source].clone()
            };
            files.push(RenderedFile { path, content, owner: rule.owner });
        }
    }
    Ok(files)
}

fn environment(pack: &Pack) -> Result<Environment<'static>, EngineError> {
    let mut env = Environment::new();
    let syntax = minijinja::syntax::SyntaxConfig::builder()
        .trim_blocks(true)
        .lstrip_blocks(true)
        .keep_trailing_newline(true)
        .build()
        .map_err(|error| EngineError::Template { pack: pack.name().into(), file: String::new(), message: describe(&error) })?;
    env.set_syntax(syntax);
    env.set_undefined_behavior(UndefinedBehavior::SemiStrict);
    env.set_auto_escape_callback(|_| AutoEscape::None);
    for (path, source) in &pack.templates {
        if path.ends_with(".j2") {
            env.add_template_owned(path.clone(), source.clone()).map_err(|error| EngineError::Template {
                pack: pack.name().into(),
                file: path.clone(),
                message: describe(&error),
            })?;
        }
    }

    let names = Arc::new(Names::new(&pack.manifest.naming));
    let n = names.clone();
    env.add_filter("pascal", move |name: String| n.pascal(&name));
    let n = names.clone();
    env.add_filter("camel", move |name: String| n.camel(&name));
    let n = names;
    env.add_filter("local", move |name: String| n.local(&name));
    env.add_filter("snake", |name: String| naming::snake_case(&name));
    env.add_filter("kebab", |name: String| naming::kebab_case(&name));
    env.add_filter("plural", |name: String| naming::plural(&name));
    env.add_filter("quote", |text: String| serde_json::to_string(&text).unwrap_or_default());
    env.add_filter("squote", |text: String| single_quote(&text));
    env.add_filter("pad", |text: String, width: usize| format!("{text:<width$}"));
    env.add_filter("prefix_lines", |text: String, prefix: String| {
        text.lines()
            .map(|line| if line.trim().is_empty() { String::new() } else { format!("{prefix}{line}") })
            .collect::<Vec<_>>()
            .join("\n")
    });
    let tables = Arc::new(pack.manifest.types.clone());
    env.add_filter("type", move |ty: Jinja, table: String| -> Result<String, Error> {
        let ty: Value = serde_json::to_value(&ty).map_err(|error| Error::new(ErrorKind::InvalidOperation, error.to_string()))?;
        let entries = tables
            .get(&table)
            .ok_or_else(|| Error::new(ErrorKind::InvalidOperation, format!("target.toml has no type table `{table}`")))?;
        spell_type(&ty, entries, &table)
    });
    env.add_filter("nonnull", |ty: Jinja| -> Result<Jinja, Error> {
        let mut ty: Value = serde_json::to_value(&ty).map_err(|error| Error::new(ErrorKind::InvalidOperation, error.to_string()))?;
        if let Value::Object(map) = &mut ty {
            map.insert("optional".into(), Value::Bool(false));
            if let Some(Value::String(spelling)) = map.get("spelling").cloned() {
                map.insert("spelling".into(), Value::String(spelling.trim_end_matches('?').to_owned()));
            }
        }
        Ok(Jinja::from(Serde(ty)))
    });
    env.add_function("type_message", |ty: Jinja| -> Result<String, Error> {
        let ty: Value = serde_json::to_value(&ty).map_err(|error| Error::new(ErrorKind::InvalidOperation, error.to_string()))?;
        Ok(http::type_message(&type_from_context(&ty)))
    });
    env.add_function("code_for_status", |status: u16| http::code_for_status(status));
    Ok(env)
}

/// A single-quoted string literal, with `\\` and `'` escaped: PHP and Python read it without
/// interpolation.
fn single_quote(text: &str) -> String {
    format!("'{}'", text.replace('\\', "\\\\").replace('\'', "\\'"))
}

/// Spells a context type with a type table: an entry per scalar name, `enum`, `model` and
/// `list` (with `{name}` and `{item}`), and `?` for optional values (`{inner}`), which an
/// entry `<name>?` overrides for one kind: `"model?" = "{inner}"`.
fn spell_type(ty: &Value, table: &IndexMap<String, String>, table_name: &str) -> Result<String, Error> {
    let entry = |key: &str| -> Result<&String, Error> {
        table.get(key).ok_or_else(|| Error::new(ErrorKind::InvalidOperation, format!("type table `{table_name}` has no entry `{key}`")))
    };
    let name = ty["name"].as_str().unwrap_or("null");
    let inner = match name {
        "list" => {
            let item = spell_type(&ty["item"], table, table_name)?;
            entry("list")?.replace("{item}", &item)
        }
        "enum" => entry("enum")?.replace("{name}", ty["enum"].as_str().unwrap_or_default()),
        "model" => entry("model")?.replace("{name}", ty["model"].as_str().unwrap_or_default()),
        scalar => entry(scalar)?.clone(),
    };
    if ty["optional"].as_bool() == Some(true) && name != "null" {
        let pattern = match table.get(&format!("{name}?")) {
            Some(pattern) => pattern,
            None => entry("?")?,
        };
        return Ok(pattern.replace("{inner}", &inner));
    }
    Ok(inner)
}

fn type_from_context(ty: &Value) -> Type {
    let base = match ty["name"].as_str().unwrap_or("null") {
        "list" => Type::list(type_from_context(&ty["item"])),
        "enum" => Type::Enum(ty["enum"].as_str().unwrap_or_default().into()),
        "model" => Type::Model(ty["model"].as_str().unwrap_or_default().into()),
        name => Type::scalar(name).unwrap_or(Type::Null),
    };
    if ty["optional"].as_bool() == Some(true) { Type::optional(base) } else { base }
}

/// A relative path without `..`, with `/` separators.
fn check_path(path: &str) -> Option<String> {
    let path = path.trim().replace('\\', "/");
    let valid = !path.is_empty()
        && !path.starts_with('/')
        && !path.contains(':')
        && path.split('/').all(|part| !part.is_empty() && part != "." && part != "..");
    valid.then_some(path)
}

/// Removes trailing white space, leading blank lines and (optionally) repeated blank lines, and
/// ends the text with one newline.
pub fn normalize(text: &str, collapse_blank_lines: bool) -> String {
    let mut out = String::with_capacity(text.len());
    let mut blank_run = 0;
    for line in text.lines() {
        let line = line.trim_end();
        if line.is_empty() {
            blank_run += 1;
            if out.is_empty() || (collapse_blank_lines && blank_run > 1) {
                continue;
            }
        } else {
            blank_run = 0;
        }
        out.push_str(line);
        out.push('\n');
    }
    while out.ends_with("\n\n") {
        out.pop();
    }
    out
}

fn describe(error: &Error) -> String {
    let mut message = error.to_string();
    let mut source = std::error::Error::source(error);
    while let Some(cause) = source {
        message.push_str(&format!(": {cause}"));
        source = cause.source();
    }
    if let (Some(name), Some(line)) = (error.name(), error.line()) {
        message = format!("{name}:{line}: {message}");
    }
    message
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn spells_types_with_a_table() {
        let table: IndexMap<String, String> =
            [("string", "string"), ("int", "int64"), ("model", "*{name}"), ("list", "[]{item}"), ("?", "*{inner}"), ("model?", "{inner}")]
                .into_iter()
                .map(|(key, value)| (key.to_owned(), value.to_owned()))
                .collect();
        let spell = |ty: Value| spell_type(&ty, &table, "go").map_err(|error| error.to_string());
        assert_eq!(spell(json!({ "name": "int", "optional": true })), Ok("*int64".into()));
        assert_eq!(spell(json!({ "name": "model", "model": "Post", "optional": true })), Ok("*Post".into()));
        assert_eq!(
            spell(json!({ "name": "list", "optional": false, "item": { "name": "string", "optional": false } })),
            Ok("[]string".into())
        );
        assert!(spell(json!({ "name": "float", "optional": false })).is_err_and(|error| error.contains("no entry `float`")));
    }

    #[test]
    fn single_quotes() {
        assert_eq!(single_quote(r"it's a\b $x"), r"'it\'s a\\b $x'");
    }

    #[test]
    fn normalizes_white_space() {
        assert_eq!(normalize("\n\na  \n\n\n\tb\t\n\n", true), "a\n\n\tb\n");
        assert_eq!(normalize("a\n\n\nb", false), "a\n\n\nb\n");
    }

    #[test]
    fn rejects_paths_outside_the_output() {
        assert_eq!(check_path("internal/app/post.go"), Some("internal/app/post.go".into()));
        assert_eq!(check_path("../x"), None);
        assert_eq!(check_path("/etc/x"), None);
        assert_eq!(check_path("a//b"), None);
    }
}
