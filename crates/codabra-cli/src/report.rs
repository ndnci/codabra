//! Terminal output: diagnostics, summaries and migration reports. Colors are dropped when the
//! output is not a terminal or `NO_COLOR` is set.

use anstream::{eprintln, println};
use anstyle::{AnsiColor, Style};
use codabra_compiler::{Diagnostic, Severity};
use codabra_ir::Application;
use codabra_migrate::Migration;

const ERROR: Style = AnsiColor::Red.on_default().bold();
const WARNING: Style = AnsiColor::Yellow.on_default().bold();
const ARROW: Style = AnsiColor::Blue.on_default().bold();
const SUCCESS: Style = AnsiColor::Green.on_default().bold();
const ADDED: Style = AnsiColor::Green.on_default();
const REMOVED: Style = AnsiColor::Red.on_default();
const DIM: Style = Style::new().dimmed();

pub fn diagnostics(diagnostics: &[Diagnostic]) {
    for diagnostic in diagnostics {
        let (style, label) = match diagnostic.severity {
            Severity::Error => (ERROR, "error"),
            Severity::Warning => (WARNING, "warning"),
        };
        eprintln!("{style}{label}{style:#}: {}", diagnostic.message);
        let mut place = codabra_config::portable(&diagnostic.file);
        if let Some(line) = diagnostic.line {
            place.push_str(&format!(":{line}"));
            if let Some(column) = diagnostic.column {
                place.push_str(&format!(":{column}"));
            }
        }
        if diagnostic.path.is_empty() {
            eprintln!("  {ARROW}-->{ARROW:#} {place}");
        } else {
            eprintln!("  {ARROW}-->{ARROW:#} {place} {DIM}at{DIM:#} {}", diagnostic.path);
        }
        if let Some(help) = &diagnostic.help {
            eprintln!("  {ARROW}={ARROW:#} help: {help}");
        }
        eprintln!();
    }
}

/// `2 errors, 1 warning`.
pub fn counts(diagnostics: &[Diagnostic]) -> String {
    let errors = diagnostics.iter().filter(|diagnostic| diagnostic.is_error()).count();
    let warnings = diagnostics.len() - errors;
    let mut parts = Vec::new();
    if errors > 0 {
        parts.push(plural(errors, "error"));
    }
    if warnings > 0 {
        parts.push(plural(warnings, "warning"));
    }
    parts.join(", ")
}

pub fn failure(diagnostics: &[Diagnostic]) {
    eprintln!("{ERROR}✖{ERROR:#} {}", counts(diagnostics));
}

pub fn success(application: &Application, diagnostics: &[Diagnostic]) {
    let sections = [
        (application.models.len(), "model"),
        (application.endpoints.len(), "endpoint"),
        (application.functions.len(), "function"),
        (application.policies.len(), "policy"),
        (application.events.len(), "event handler"),
        (application.views.len(), "view"),
    ];
    let summary: Vec<String> = sections.iter().filter(|(count, _)| *count > 0).map(|(count, name)| plural(*count, name)).collect();
    let mut line = format!("{SUCCESS}✔{SUCCESS:#} {} is valid: {}", application.name, summary.join(", "));
    if !diagnostics.is_empty() {
        line.push_str(&format!(" ({})", counts(diagnostics)));
    }
    eprintln!("{line}");
}

pub fn migration(migration: &Migration, applied: bool) {
    let verb = if applied { "Migrated" } else { "Would migrate" };
    println!("{SUCCESS}{verb}{SUCCESS:#} {}", migration.root.display());
    for (path, _) in &migration.writes {
        println!("  {ADDED}+ {}{ADDED:#}", codabra_config::portable(path));
    }
    for path in &migration.removals {
        println!("  {REMOVED}- {}{REMOVED:#}", codabra_config::portable(path));
    }
    if !migration.notes.is_empty() {
        println!("  {WARNING}Read before generating:{WARNING:#}");
        for note in &migration.notes {
            println!("  • {note}");
        }
    }
}

pub fn error(message: impl std::fmt::Display) {
    eprintln!("{ERROR}error{ERROR:#}: {message}");
}

pub fn info(message: impl std::fmt::Display) {
    eprintln!("{ARROW}ℹ{ARROW:#} {message}");
}

fn plural(count: usize, name: &str) -> String {
    let name = match (count, name) {
        (1, _) => name.to_string(),
        (_, "policy") => "policies".to_string(),
        _ => format!("{name}s"),
    };
    format!("{count} {name}")
}
