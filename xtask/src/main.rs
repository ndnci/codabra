//! Repository tasks, run with `cargo xtask`:
//!
//! - `targets update` moves the versions the built-in packs pin to the latest releases, bumps the
//!   revision of every pack whose output changes and regenerates its lock files.
//! - `targets docs` writes the documentation pages generated from the packs.

mod docs;
mod locks;
mod packs;
mod sources;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::Result;
use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(about = "Repository tasks")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Tasks on the built-in target packs (targets/).
    #[command(subcommand)]
    Targets(Targets),
}

#[derive(Subcommand)]
enum Targets {
    /// Moves pinned versions to the latest releases and regenerates the lock files.
    Update {
        /// Only these packs (default: all).
        #[arg(long = "pack")]
        packs: Vec<String>,
        /// Writes a Markdown summary of the changes there.
        #[arg(long)]
        summary: Option<PathBuf>,
        /// Leaves lock files as they are (no Docker).
        #[arg(long)]
        skip_locks: bool,
    },
    /// Regenerates the lock files of the packs, whether or not a version moved.
    Locks {
        /// Only these packs (default: all).
        #[arg(long = "pack")]
        packs: Vec<String>,
    },
    /// Writes the documentation generated from the packs.
    Docs {
        /// Fails, without writing, when the pages are not current.
        #[arg(long)]
        check: bool,
    },
}

fn main() -> Result<ExitCode> {
    let cli = Cli::parse();
    let root = repository();
    match cli.command {
        Command::Targets(Targets::Update { packs, summary, skip_locks }) => {
            let changes = update(&root, &packs, skip_locks)?;
            let text = summary_text(&changes);
            print!("{text}");
            if let Some(path) = summary {
                fs::write(path, &text)?;
            }
            docs::write(&root, false)?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Targets(Targets::Locks { packs }) => {
            for name in packs::names(&root)? {
                if packs.is_empty() || packs.contains(&name) {
                    locks::regenerate(&root, &name)?;
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Targets(Targets::Docs { check }) => {
            let current = docs::write(&root, check)?;
            if check && !current {
                eprintln!("the generated documentation is out of date: run `cargo xtask targets docs`");
                return Ok(ExitCode::FAILURE);
            }
            if !current {
                println!("updated the generated documentation");
            }
            Ok(ExitCode::SUCCESS)
        }
    }
}

/// The repository root: the parent of this crate.
fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().map_or_else(|| PathBuf::from("."), Path::to_path_buf)
}

/// One version a pack moved.
struct Change {
    pack: String,
    key: String,
    from: String,
    to: String,
}

fn update(root: &Path, only: &[String], skip_locks: bool) -> Result<Vec<Change>> {
    let mut changes = Vec::new();
    for name in packs::names(root)? {
        if !only.is_empty() && !only.contains(&name) {
            continue;
        }
        let path = root.join("targets").join(&name).join("target.toml");
        let mut text = fs::read_to_string(&path)?;
        let own: toml::Table = text.parse()?;
        let versions = own.get("versions").and_then(toml::Value::as_table).cloned().unwrap_or_default();
        let pack_sources = own.get("sources").and_then(toml::Value::as_table).cloned().unwrap_or_default();
        let mut changed = false;
        for (key, source) in &pack_sources {
            let (Some(source), Some(current)) = (source.as_str(), versions.get(key).and_then(toml::Value::as_str)) else {
                continue;
            };
            let latest = sources::latest(source)?;
            let next = sources::fit(&latest, current);
            if sources::newer(&next, current) {
                text = packs::set_version(&text, key, &next)?;
                changes.push(Change { pack: name.clone(), key: key.clone(), from: current.to_owned(), to: next });
                changed = true;
            }
        }
        if changed {
            text = packs::bump_revision(&text)?;
            fs::write(&path, text)?;
        }
    }
    if !skip_locks {
        // A pack's output also changes with the versions of the packs it extends.
        let moved: Vec<&str> = changes.iter().map(|change| change.pack.as_str()).collect();
        for name in packs::names(root)? {
            if packs::lineage(root, &name)?.iter().any(|pack| moved.contains(&pack.as_str())) {
                locks::regenerate(root, &name)?;
            }
        }
    }
    Ok(changes)
}

fn summary_text(changes: &[Change]) -> String {
    if changes.is_empty() {
        return "Every target pack pins the latest releases.\n".into();
    }
    let mut text = String::from("Versions moved to the latest releases:\n\n| Pack | Version | From | To |\n| --- | --- | --- | --- |\n");
    for change in changes {
        text.push_str(&format!("| `{}` | `{}` | {} | {} |\n", change.pack, change.key, change.from, change.to));
    }
    text.push_str("\nThe lock files of these packs and of the packs that extend them are regenerated, and their revisions bumped. The conformance suite of this pull request shows whether the templates still fit.\n");
    text
}
