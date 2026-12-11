//! Codabra's file format.
//!
//! A project is a `codabra.yml` file (project settings, and optionally specification sections)
//! and the specification documents of the directories it includes (`codabra/` by default), in
//! YAML or JSON. [`load`] reads them all; the compiler turns them into the canonical model.

mod load;
pub mod schema;
pub mod spec;
mod values;

pub use load::{
    DEFAULT_INCLUDE, DOCUMENT_EXTENSIONS, LoadError, PROJECT_FILES, Project, Settings, SourceDocument, SourceError, find_root, load, parse,
    project_file,
};
pub use spec::*;
pub use values::{BoolOrList, OneOrMany, Scalar};

/// A path of the project as shown to people: with `/` between components on every platform.
pub fn portable(path: &std::path::Path) -> String {
    let text = path.to_string_lossy();
    if std::path::MAIN_SEPARATOR == '\\' { text.replace('\\', "/") } else { text.into_owned() }
}

/// Targets Codabra can generate. Target packs will provide this list.
pub const KNOWN_TARGETS: [&str; 5] = ["nextjs", "node", "php", "go", "symfony"];

/// Built-in feature kits.
pub const KNOWN_FEATURES: [&str; 3] = ["auth", "admin", "comments"];
