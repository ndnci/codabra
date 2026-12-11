//! Finds where a value is in the text of a document, from its path (`models.User.fields.email`,
//! `policies.P.rules[1].when`), so that problems found after parsing still point at a line.

/// A segment of a path.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Segment {
    Key(String),
    Index(usize),
}

fn segments(path: &str) -> Vec<Segment> {
    let mut list = Vec::new();
    let mut chars = path.chars().peekable();
    let mut key = String::new();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                for c in chars.by_ref() {
                    if c == '"' {
                        break;
                    }
                    key.push(c);
                }
            }
            '.' => {
                if !key.is_empty() {
                    list.push(Segment::Key(std::mem::take(&mut key)));
                }
            }
            '[' => {
                if !key.is_empty() {
                    list.push(Segment::Key(std::mem::take(&mut key)));
                }
                let mut digits = String::new();
                for c in chars.by_ref() {
                    if c == ']' {
                        break;
                    }
                    digits.push(c);
                }
                if let Ok(index) = digits.parse() {
                    list.push(Segment::Index(index));
                }
            }
            _ => key.push(c),
        }
    }
    if !key.is_empty() {
        list.push(Segment::Key(key));
    }
    list
}

/// The indentation of a line, counting the `- ` of list items as indentation.
fn content(line: &str) -> (usize, &str) {
    let mut rest = line.trim_start_matches(' ');
    while let Some(after) = rest.strip_prefix("- ") {
        rest = after.trim_start_matches(' ');
    }
    (line.len() - rest.len(), rest)
}

fn is_blank(line: &str) -> bool {
    let trimmed = line.trim_start();
    trimmed.is_empty() || trimmed.starts_with('#')
}

/// Whether `text` starts with the key `key` followed by `:`.
fn starts_with_key(text: &str, key: &str) -> bool {
    for quote in ["", "\"", "'"] {
        if let Some(rest) = text.strip_prefix(quote).and_then(|rest| rest.strip_prefix(key)).and_then(|rest| rest.strip_prefix(quote))
            && rest.trim_start().starts_with(':')
        {
            return true;
        }
    }
    false
}

/// The line (from 1) and column (from 1) of the value at `path` in the YAML or JSON `text`;
/// the closest enclosing value that is found when the path goes inside a one-line collection.
pub fn locate(text: &str, path: &str) -> Option<(usize, usize)> {
    let lines: Vec<&str> = text.lines().collect();
    let mut found: Option<(usize, usize)> = None;
    // Lines of the current value, after its own line, and the indentation of that line.
    let mut range = 0..lines.len();
    let mut parent: isize = -1;
    let mut after_item = false;
    for segment in segments(path) {
        if let Some((line, _)) = found
            && !after_item
        {
            let own = lines[line];
            // Inside a one-line collection, the line of the collection is the answer.
            let value = own.split_once(':').map_or(own, |(_, value)| value).trim();
            let opened = value.matches(['{', '[']).count();
            if value.starts_with(['{', '[']) && opened == value.matches(['}', ']']).count() {
                break;
            }
        }
        after_item = matches!(segment, Segment::Index(_));
        let next = match &segment {
            Segment::Key(key) => range.clone().find(|&index| {
                let line = lines[index];
                if is_blank(line) {
                    return false;
                }
                let (indent, rest) = content(line);
                // JSON: `"key": ...` anywhere at the depth of the children.
                (indent as isize > parent && starts_with_key(rest.trim_start_matches(['{', ' ']), key))
                    || (rest.starts_with('{') && starts_with_key(rest.trim_start_matches(['{', ' ']), key))
            }),
            Segment::Index(position) => {
                // List items: the lines that start with `- ` at the first depth below the parent.
                let mut depth = None;
                let mut items = range.clone().filter(|&index| {
                    let line = lines[index];
                    if is_blank(line) {
                        return false;
                    }
                    let indent = line.len() - line.trim_start_matches(' ').len();
                    let item = line.trim_start().starts_with("- ") || line.trim() == "-";
                    if indent as isize <= parent && found.is_some() && !item {
                        return false;
                    }
                    if item && depth.is_none() {
                        depth = Some(indent);
                    }
                    item && Some(indent) == depth
                });
                items.nth(*position)
            }
        };
        let Some(line) = next else { break };
        let (indent, _) = content(lines[line]);
        let own_indent = match segment {
            // The children of a list item are indented past its `- `.
            Segment::Index(_) => (lines[line].len() - lines[line].trim_start_matches(' ').len()) as isize,
            Segment::Key(_) => indent as isize,
        };
        found = Some((line, indent));
        let end = (line + 1..range.end)
            .find(|&index| {
                let candidate = lines[index];
                !is_blank(candidate) && (candidate.len() - candidate.trim_start_matches(' ').len()) as isize <= own_indent
            })
            .unwrap_or(range.end);
        // A list item's keys start on its own line.
        range = if matches!(segment, Segment::Index(_)) { line..end } else { line + 1..end };
        parent = if matches!(segment, Segment::Index(_)) { own_indent } else { indent as isize };
    }
    found.map(|(line, column)| (line + 1, column + 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPEC: &str = "\
# A comment
models:
  Task:
    owner: author
    fields:
      author: Account
      title:
        type: string
        rules: [not_blank, { max_length: 200 }]
      priority: { type: Priority, default: normal }

policies:
  TaskPolicy:
    model: Task
    rules:
      - allow: create
        when: user != null
      - allow: [read, update]
        when: owner
";

    #[test]
    fn finds_keys_by_indentation() {
        assert_eq!(locate(SPEC, "models"), Some((2, 1)));
        assert_eq!(locate(SPEC, "models.Task"), Some((3, 3)));
        assert_eq!(locate(SPEC, "models.Task.fields.title.type"), Some((8, 9)));
        assert_eq!(locate(SPEC, "models.Task.owner"), Some((4, 5)));
    }

    #[test]
    fn finds_list_items() {
        assert_eq!(locate(SPEC, "policies.TaskPolicy.rules[0].when"), Some((17, 9)));
        assert_eq!(locate(SPEC, "policies.TaskPolicy.rules[1]"), Some((18, 9)));
        assert_eq!(locate(SPEC, "policies.TaskPolicy.rules[1].when"), Some((19, 9)));
    }

    #[test]
    fn stops_at_one_line_collections_and_missing_keys() {
        assert_eq!(locate(SPEC, "models.Task.fields.priority.type").map(|(line, _)| line), Some(10));
        assert_eq!(locate(SPEC, "models.Task.fields.title.rules[1].max_length").map(|(line, _)| line), Some(9));
        assert_eq!(locate(SPEC, "models.Task.fields.missing").map(|(line, _)| line), Some(5), "the closest parent");
        assert_eq!(locate(SPEC, "nothing"), None);
    }

    #[test]
    fn reads_quoted_keys_and_json() {
        assert_eq!(locate("routes:\n  \"/a.b\":\n    x: 1\n", "routes.\"/a.b\".x"), Some((3, 5)));
        let json = "{\n  \"models\": {\n    \"User\": {\n      \"fields\": {}\n    }\n  }\n}\n";
        assert_eq!(locate(json, "models.User.fields").map(|(line, _)| line), Some(4));
    }
}
