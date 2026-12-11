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

use codabra_config::{Document, KNOWN_TARGETS, LoadError, Project};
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
pub fn compile_dir(root: &Path) -> Result<Compilation, LoadError> {
    match codabra_config::load(root) {
        Ok(project) => Ok(compile(&project)),
        Err(LoadError::Invalid(errors)) => {
            Ok(Compilation { application: None, diagnostics: errors.into_iter().map(Diagnostic::from).collect() })
        }
        Err(error) => Err(error),
    }
}

/// Compiles a loaded project.
pub fn compile(project: &Project) -> Compilation {
    let mut sink = Sink::default();
    for (name, spec) in &project.settings.targets {
        let target = spec.target.as_deref().unwrap_or(name);
        if !KNOWN_TARGETS.contains(&target) {
            let at = At::new(&project.file, "targets").key(name);
            let at = if spec.target.is_some() { at.key("target") } else { at };
            let help = did_you_mean(target, KNOWN_TARGETS).or_else(|| Some(format!("targets: {}", KNOWN_TARGETS.join(", "))));
            sink.error_help(&at, format!("unknown target `{target}`"), help);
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
