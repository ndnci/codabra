//! Problems found while compiling.

use std::fmt;
use std::path::{Path, PathBuf};

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
}

/// A problem, located by file and by the path of the value in the document
/// (`models.User.fields.email`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Diagnostic {
    pub severity: Severity,
    #[serde(serialize_with = "serialize_path")]
    pub file: PathBuf,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub column: Option<usize>,
    pub path: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub help: Option<String>,
}

fn serialize_path<S: serde::Serializer>(path: &Path, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&codabra_config::portable(path))
}

impl Diagnostic {
    pub fn is_error(&self) -> bool {
        self.severity == Severity::Error
    }
}

impl From<codabra_config::SourceError> for Diagnostic {
    fn from(error: codabra_config::SourceError) -> Diagnostic {
        Diagnostic {
            severity: Severity::Error,
            file: error.file,
            line: error.line,
            column: error.column,
            path: error.path.filter(|path| path != ".").unwrap_or_default(),
            message: error.message,
            help: None,
        }
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let severity = match self.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
        };
        write!(f, "{severity}: {}", codabra_config::portable(&self.file))?;
        if let Some(line) = self.line {
            write!(f, ":{line}")?;
            if let Some(column) = self.column {
                write!(f, ":{column}")?;
            }
        }
        if !self.path.is_empty() {
            write!(f, ": {}", self.path)?;
        }
        write!(f, ": {}", self.message)?;
        if let Some(help) = &self.help {
            write!(f, " ({help})")?;
        }
        Ok(())
    }
}

/// Where a value comes from: a file and a path inside it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct At {
    pub file: PathBuf,
    pub path: String,
}

impl At {
    pub fn new(file: &Path, path: impl Into<String>) -> At {
        At { file: file.to_path_buf(), path: path.into() }
    }

    /// A key below this path: `models.User` + `fields` → `models.User.fields`.
    pub fn key(&self, key: impl fmt::Display) -> At {
        let key = key.to_string();
        let needs_quotes = key.contains(['.', ' ', '/']);
        let path = match (self.path.is_empty(), needs_quotes) {
            (true, false) => key,
            (true, true) => format!("\"{key}\""),
            (false, false) => format!("{}.{key}", self.path),
            (false, true) => format!("{}.\"{key}\"", self.path),
        };
        At { file: self.file.clone(), path }
    }

    pub fn index(&self, index: usize) -> At {
        At { file: self.file.clone(), path: format!("{}[{index}]", self.path) }
    }
}

/// Collects diagnostics.
#[derive(Debug, Default)]
pub(crate) struct Sink {
    pub diagnostics: Vec<Diagnostic>,
}

impl Sink {
    pub fn error(&mut self, at: &At, message: impl Into<String>) {
        self.push(Severity::Error, at, message.into(), None);
    }

    pub fn error_help(&mut self, at: &At, message: impl Into<String>, help: Option<String>) {
        self.push(Severity::Error, at, message.into(), help);
    }

    pub fn warning(&mut self, at: &At, message: impl Into<String>) {
        self.push(Severity::Warning, at, message.into(), None);
    }

    fn push(&mut self, severity: Severity, at: &At, message: String, help: Option<String>) {
        self.diagnostics.push(Diagnostic {
            severity,
            file: at.file.clone(),
            line: None,
            column: None,
            path: at.path.clone(),
            message,
            help,
        });
    }

    pub fn error_count(&self) -> usize {
        self.diagnostics.iter().filter(|diagnostic| diagnostic.is_error()).count()
    }

    pub fn has_errors(&self) -> bool {
        self.diagnostics.iter().any(Diagnostic::is_error)
    }
}
