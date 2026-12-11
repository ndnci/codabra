//! Compiles a Codabra project into the canonical application model ([`codabra_ir::Application`]).
//!
//! Compilation resolves every name, types every expression and spells out every implicit
//! behaviour. It reports all the problems it finds at once, each located by file and document
//! path, and produces an application only when there is no error.

mod collect;
mod compile;
pub mod diagnostic;
pub mod expr;
mod features;
mod suggest;

use std::path::{Path, PathBuf};

use codabra_config::{Document, LoadError, Project};
use codabra_ir::{Application, IR_VERSION};

pub use diagnostic::{Diagnostic, Severity};

use crate::compile::Compiler;
use crate::diagnostic::{At, Sink};
use crate::suggest::did_you_mean;

/// The result of [`compile`].
#[derive(Debug, Clone, PartialEq)]
pub struct Compilation {
    /// The application, when there is no error.
    pub application: Option<Application>,
    /// Errors and warnings, in the order they were found.
    pub diagnostics: Vec<Diagnostic>,
}

impl Compilation {
    pub fn has_errors(&self) -> bool {
        self.diagnostics.iter().any(Diagnostic::is_error)
    }
}

/// Loads and compiles the project at `root`. Problems in the files (syntax, unknown keys, wrong
/// value types) are reported as diagnostics; only a missing or unreadable project is an error.
/// `packs` names the target packs a target may use.
pub fn compile_dir(root: &Path, packs: &[String]) -> Result<Compilation, LoadError> {
    match codabra_config::load(root) {
        Ok(project) => {
            let mut compilation = compile(&project, packs);
            locate_lines(root, &mut compilation.diagnostics);
            Ok(compilation)
        }
        Err(LoadError::Invalid(errors)) => {
            Ok(Compilation { application: None, diagnostics: errors.into_iter().map(Diagnostic::from).collect() })
        }
        Err(error) => Err(error),
    }
}

/// Gives a line to the diagnostics found after parsing, which know only the path of their
/// value, by finding that path in the text of their file.
fn locate_lines(root: &Path, diagnostics: &mut [Diagnostic]) {
    let mut texts: std::collections::HashMap<PathBuf, Option<String>> = std::collections::HashMap::new();
    for diagnostic in diagnostics.iter_mut().filter(|diagnostic| diagnostic.line.is_none() && !diagnostic.path.is_empty()) {
        let text = texts.entry(diagnostic.file.clone()).or_insert_with(|| std::fs::read_to_string(root.join(&diagnostic.file)).ok());
        if let Some((line, column)) = text.as_deref().and_then(|text| codabra_config::locate(text, &diagnostic.path)) {
            diagnostic.line = Some(line);
            diagnostic.column = Some(column);
        }
    }
}

/// Compiles a loaded project. `packs` names the target packs a target may use.
pub fn compile(project: &Project, packs: &[String]) -> Compilation {
    let mut sink = Sink::default();
    for (name, spec) in &project.settings.targets {
        let target = spec.target.as_deref().unwrap_or(name);
        if !packs.iter().any(|pack| pack == target) {
            let at = At::new(&project.file, "targets").key(name);
            let at = if spec.target.is_some() { at.key("target") } else { at };
            let help =
                did_you_mean(target, packs.iter().map(String::as_str)).or_else(|| Some(format!("target packs: {}", packs.join(", "))));
            sink.error_help(&at, format!("unknown target pack `{target}`"), help);
        }
    }

    let documents: Vec<(PathBuf, Document)> =
        project.documents.iter().map(|source| (source.file.clone(), source.document.clone())).collect();
    let collected = collect::collect(&documents, &project.settings.features, &project.file, &mut sink);
    let mut compiler = Compiler::new(&collected, &mut sink);
    compiler.run();
    let Compiler { enums, models, auth, functions, policies, endpoints, events, views, .. } = compiler;

    let application = (!sink.has_errors()).then(|| Application {
        ir_version: IR_VERSION,
        name: project.settings.name.clone(),
        features: collected.features.clone(),
        enums,
        models,
        auth,
        functions,
        endpoints,
        policies,
        events,
        views,
    });
    Compilation { application, diagnostics: sink.diagnostics }
}
