//! Writes JSON values as block-style YAML, the way people write Codabra files.

use serde_json::Value;

/// `value` as a YAML document. Mappings and sequences use block style; short mappings of
/// scalars are written inline (`{ id: id }`).
pub fn to_yaml(value: &Value) -> String {
    let mut out = String::new();
    match value {
        Value::Object(map) if !map.is_empty() => write_map(&mut out, map, 0),
        Value::Array(items) if !items.is_empty() => write_seq(&mut out, items, 0),
        other => {
            out.push_str(&inline(other));
            out.push('\n');
        }
    }
    out
}

const INLINE_WIDTH: usize = 60;

fn write_map(out: &mut String, map: &serde_json::Map<String, Value>, indent: usize) {
    for (key, value) in map {
        out.push_str(&" ".repeat(indent));
        out.push_str(&scalar(key));
        out.push(':');
        write_value(out, value, indent);
    }
}

fn write_seq(out: &mut String, items: &[Value], indent: usize) {
    for item in items {
        out.push_str(&" ".repeat(indent));
        out.push('-');
        match item {
            // A one-key mapping reads better as `- return: result` than `- { return: result }`.
            Value::Object(map) if !map.is_empty() && (map.len() == 1 || short_inline(item).is_none()) => {
                // The first key goes on the dash line.
                let mut nested = String::new();
                write_map(&mut nested, map, indent + 2);
                out.push(' ');
                out.push_str(nested.trim_start());
            }
            _ => write_value(out, item, indent),
        }
    }
}

/// Writes what follows `key:` or `-`.
fn write_value(out: &mut String, value: &Value, indent: usize) {
    if let Some(text) = short_inline(value) {
        out.push(' ');
        out.push_str(&text);
        out.push('\n');
        return;
    }
    out.push('\n');
    match value {
        Value::Object(map) => write_map(out, map, indent + 2),
        Value::Array(items) => write_seq(out, items, indent + 2),
        // Scalars are always written inline.
        _ => {}
    }
}

/// The value on one line, when it is a scalar or a short collection of scalars.
fn short_inline(value: &Value) -> Option<String> {
    let text = match value {
        Value::Object(map) if map.is_empty() => "{}".to_string(),
        Value::Array(items) if items.is_empty() => "[]".to_string(),
        Value::Object(map) if map.values().all(is_scalar) => {
            format!("{{ {} }}", map.iter().map(|(key, value)| format!("{}: {}", scalar(key), inline(value))).collect::<Vec<_>>().join(", "))
        }
        Value::Array(items) if items.iter().all(is_scalar) => format!("[{}]", items.iter().map(inline).collect::<Vec<_>>().join(", ")),
        Value::Object(_) | Value::Array(_) => return None,
        other => return Some(inline(other)),
    };
    (text.len() <= INLINE_WIDTH).then_some(text)
}

fn is_scalar(value: &Value) -> bool {
    !matches!(value, Value::Object(_) | Value::Array(_))
}

fn inline(value: &Value) -> String {
    match value {
        Value::Null => "null".into(),
        Value::Bool(flag) => flag.to_string(),
        Value::Number(number) => number.to_string(),
        Value::String(text) => scalar(text),
        Value::Array(items) => format!("[{}]", items.iter().map(inline).collect::<Vec<_>>().join(", ")),
        Value::Object(map) => {
            format!("{{ {} }}", map.iter().map(|(key, value)| format!("{}: {}", scalar(key), inline(value))).collect::<Vec<_>>().join(", "))
        }
    }
}

/// A string, plain when YAML reads it back as the same string, double-quoted otherwise.
fn scalar(text: &str) -> String {
    if is_plain(text) { text.to_string() } else { serde_json::to_string(text).unwrap_or_default() }
}

fn is_plain(text: &str) -> bool {
    let Some(first) = text.chars().next() else { return false };
    let reserved_start = "-?:,[]{}#&*!|>'\"%@`".contains(first) || first.is_whitespace();
    let ambiguous = matches!(text.to_ascii_lowercase().as_str(), "true" | "false" | "null" | "~" | "yes" | "no" | "on" | "off" | "y" | "n")
        || text.parse::<f64>().is_ok()
        || text.starts_with("0x")
        || text.starts_with("0o")
        || text.starts_with('.');
    let breaks = text.contains(": ")
        || text.contains(" #")
        || text.ends_with(':')
        || text.ends_with(char::is_whitespace)
        || text.contains(['\n', '\r', '\t', ',', '[', ']', '{', '}']);
    !reserved_start && !ambiguous && !breaks
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn writes_block_yaml() {
        let value = json!({
            "models": { "User": { "fields": { "email": "string", "age": { "type": "int", "optional": true } } } },
            "steps": [{ "find": "User", "where": { "id": "id" }, "as": "user" }, { "return": "'yes'" }],
            "list": ["a", "b"],
            "text": "a: b",
            "flag": "true",
        });
        let text = to_yaml(&value);
        insta::assert_snapshot!(text);
        // Read back with the loader of the CLI.
        let back: Value = codabra_config::parse(std::path::Path::new("test.yml"), &text).unwrap();
        assert_eq!(back, value);
    }
}
