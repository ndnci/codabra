//! Terminal output: diagnostics, summaries and migration reports. Colors are dropped when the
//! output is not a terminal or `NO_COLOR` is set.

use anstream::{eprintln, println};
use anstyle::{AnsiColor, Style};
use codabra_compiler::{Diagnostic, Severity};
use codabra_engine::{ChangeKind, Conflict, ConflictReason, Pack, Plan};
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

/// The files a generation writes and deletes, then a summary per target.
pub fn plan(plan: &Plan, dry_run: bool) {
    let mut targets: Vec<&str> = plan.changes.iter().map(|change| change.target.as_str()).collect();
    targets.dedup();
    for target in targets {
        let changes: Vec<_> = plan.changes.iter().filter(|change| change.target == target).collect();
        for change in &changes {
            match change.kind {
                ChangeKind::Create => println!("  {ADDED}+ {}{ADDED:#}", change.path),
                ChangeKind::Update => println!("  {WARNING}~{WARNING:#} {}", change.path),
                ChangeKind::Delete => println!("  {REMOVED}- {}{REMOVED:#}", change.path),
                ChangeKind::Unchanged | ChangeKind::Skip => {}
            }
        }
        let count = |kind: ChangeKind| changes.iter().filter(|change| change.kind == kind).count();
        let verb = if dry_run { "would be" } else { "" };
        let mut parts = Vec::new();
        for (kind, label) in [
            (ChangeKind::Create, "created"),
            (ChangeKind::Update, "updated"),
            (ChangeKind::Delete, "deleted"),
            (ChangeKind::Unchanged, "unchanged"),
        ] {
            let n = count(kind);
            if n > 0 {
                parts.push(format!("{n} {label}"));
            }
        }
        let summary = if parts.is_empty() { "no file".to_owned() } else { parts.join(", ") };
        let summary = if verb.is_empty() { summary } else { format!("{summary} ({verb} written)") };
        println!("{SUCCESS}✔{SUCCESS:#} {target}: {summary}");
    }
    for path in &plan.kept {
        eprintln!("{WARNING}warning{WARNING:#}: {path} is no longer generated but was edited by hand: it was left in place");
    }
}

/// Files that stop a generation.
pub fn conflicts(conflicts: &[Conflict]) {
    for conflict in conflicts {
        let reason = match conflict.reason {
            ConflictReason::Edited => "was edited by hand since it was generated",
            ConflictReason::NotGenerated => "exists and was not written by Codabra",
        };
        eprintln!("{ERROR}error{ERROR:#}: {} {reason}", conflict.path);
    }
    eprintln!("  {ARROW}={ARROW:#} help: keep your changes elsewhere, then run again with --force to overwrite these files");
}

/// One line per target pack.
pub fn pack(pack: &Pack) {
    let info = &pack.manifest.pack;
    let origin = match &pack.origin {
        codabra_engine::pack::Origin::Builtin => String::new(),
        codabra_engine::pack::Origin::Local(path) => format!(" {DIM}({}){DIM:#}", codabra_config::portable(path)),
    };
    println!(
        "{SUCCESS}{:<10}{SUCCESS:#} {} - {} (databases: {}){origin}",
        info.name,
        info.title,
        info.description,
        info.databases.join(", ")
    );
}
