//! Built-in feature kits: specification documents shipped with Codabra.
//!
//! A kit is written in the same format as a project. It is merged after the project's own
//! documents, and a project's definition always wins: a model of the same name receives only
//! the kit's missing fields, and any other item of the same name or key is not added.

use std::path::PathBuf;

use codabra_config::{Document, parse};

/// A kit: name, the kits it needs, and its document source.
struct Kit {
    name: &'static str,
    requires: &'static [&'static str],
    source: &'static str,
}

const KITS: [Kit; 3] = [
    Kit { name: "auth", requires: &[], source: include_str!("auth.yml") },
    Kit { name: "admin", requires: &["auth"], source: include_str!("admin.yml") },
    Kit { name: "comments", requires: &["auth"], source: include_str!("comments.yml") },
];

pub(crate) fn names() -> impl Iterator<Item = &'static str> {
    KITS.iter().map(|kit| kit.name)
}

/// The selected kits and the kits they need, dependencies first, without duplicates.
pub(crate) fn resolve(selected: &[String]) -> Vec<&'static str> {
    fn visit(name: &str, resolved: &mut Vec<&'static str>) {
        let Some(kit) = KITS.iter().find(|kit| kit.name == name) else { return };
        for requirement in kit.requires {
            visit(requirement, resolved);
        }
        if !resolved.contains(&kit.name) {
            resolved.push(kit.name);
        }
    }
    let mut resolved = Vec::new();
    for name in selected {
        visit(name, &mut resolved);
    }
    resolved
}

/// The document of a kit, and the pseudo file name its diagnostics name.
pub(crate) fn document(name: &str) -> Option<(PathBuf, Document)> {
    let kit = KITS.iter().find(|kit| kit.name == name)?;
    let file = PathBuf::from(format!("<feature {name}>"));
    // The kits are tested: a parse error here is a bug in Codabra, reported like any other.
    let document = parse::<Document>(&PathBuf::from(format!("{name}.yml")), kit.source).ok()?;
    Some((file, document))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kit_parses() {
        for kit in &KITS {
            parse::<Document>(&PathBuf::from(kit.name), kit.source).unwrap();
        }
    }

    #[test]
    fn dependencies_come_first() {
        assert_eq!(resolve(&["comments".into(), "admin".into(), "auth".into()]), ["auth", "comments", "admin"]);
    }
}
