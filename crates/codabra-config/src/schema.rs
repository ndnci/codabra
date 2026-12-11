//! JSON Schemas of the files, for editors.
//!
//! They are published with the documentation; a file opts in with a first line such as
//! `# yaml-language-server: $schema=https://ndnci.github.io/codabra/schemas/spec.schema.json`.

use crate::spec::{Document, ProjectFile};

pub const BASE_URL: &str = "https://ndnci.github.io/codabra/schemas";
pub const PROJECT_SCHEMA: &str = "codabra.schema.json";
pub const DOCUMENT_SCHEMA: &str = "spec.schema.json";

/// The schema files: `(file name, pretty JSON with a final newline)`.
pub fn files() -> Vec<(&'static str, String)> {
    vec![(PROJECT_SCHEMA, render::<ProjectFile>(PROJECT_SCHEMA)), (DOCUMENT_SCHEMA, render::<Document>(DOCUMENT_SCHEMA))]
}

/// The first line that associates a YAML file with its schema.
pub fn modeline(schema_file: &str) -> String {
    format!("# yaml-language-server: $schema={BASE_URL}/{schema_file}")
}

fn render<T: schemars::JsonSchema>(file: &str) -> String {
    let mut schema = schemars::schema_for!(T);
    schema.insert("$id".into(), format!("{BASE_URL}/{file}").into());
    let mut text = serde_json::to_string_pretty(&schema).unwrap_or_default();
    text.push('\n');
    text
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    /// The published schemas (`apps/docs/public/schemas`) match the code. Run with
    /// `UPDATE_SCHEMAS=1` to rewrite them.
    #[test]
    fn published_schemas_are_current() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../apps/docs/public/schemas");
        let update = std::env::var_os("UPDATE_SCHEMAS").is_some();
        for (name, text) in files() {
            let path = dir.join(name);
            if update {
                std::fs::create_dir_all(&dir).unwrap();
                std::fs::write(&path, &text).unwrap();
            } else {
                let published = std::fs::read_to_string(&path).unwrap_or_default();
                assert!(published == text, "{} is out of date: run `UPDATE_SCHEMAS=1 cargo test -p codabra-config`", path.display());
            }
        }
    }

    #[test]
    fn schemas_describe_the_sections() {
        let (_, project) = &files()[0];
        assert!(project.contains("\"targets\""));
        assert!(project.contains("\"models\""));
        assert!(project.contains(&format!("{BASE_URL}/{PROJECT_SCHEMA}")));
    }
}
