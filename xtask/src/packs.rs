//! The built-in packs as they are on disk, and edits of their `target.toml`.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail};
use codabra_engine::Pack;
use codabra_engine::pack::LOCAL_PACKS;
use tempfile::TempDir;

/// Names of the packs in `targets/`, sorted.
pub fn names(root: &Path) -> Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in fs::read_dir(root.join("targets"))? {
        let entry = entry?;
        if entry.path().join("target.toml").is_file() {
            names.push(entry.file_name().to_string_lossy().into_owned());
        }
    }
    names.sort();
    Ok(names)
}

/// The pack, then the packs it extends, by name.
pub fn lineage(root: &Path, name: &str) -> Result<Vec<String>> {
    let mut lineage = vec![name.to_owned()];
    let mut current = name.to_owned();
    while let Some(base) =
        own(root, &current)?.get("pack").and_then(|pack| pack.get("extends")).and_then(toml::Value::as_str).map(str::to_owned)
    {
        if lineage.contains(&base) {
            bail!("pack `{current}` extends `{base}` in a loop");
        }
        lineage.push(base.clone());
        current = base;
    }
    Ok(lineage)
}

fn own(root: &Path, name: &str) -> Result<toml::Table> {
    let path = root.join("targets").join(name).join("target.toml");
    Ok(fs::read_to_string(&path).with_context(|| path.display().to_string())?.parse()?)
}

/// A project directory whose own packs are copies of `targets/`, so that packs load as they are
/// on disk rather than as this binary embeds them.
pub fn workspace(root: &Path) -> Result<TempDir> {
    let dir = tempfile::tempdir()?;
    copy(&root.join("targets"), &dir.path().join(LOCAL_PACKS))?;
    Ok(dir)
}

/// Every built-in pack, loaded from disk.
pub fn load_all(root: &Path) -> Result<Vec<Pack>> {
    let dir = workspace(root)?;
    names(root)?.iter().map(|name| Ok(Pack::find(dir.path(), name)?)).collect()
}

pub fn copy(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// Sets `key = "value"` in the `[versions]` table, keeping the rest of the file as it is.
pub fn set_version(text: &str, key: &str, value: &str) -> Result<String> {
    edit(text, "versions", |line| {
        let name = line.split_once('=')?.0.trim().trim_matches('"');
        (name == key).then(|| format!("{} = \"{value}\"", line.split_once('=').map_or("", |(left, _)| left.trim_end())))
    })
}

/// Increments `revision` in the `[pack]` table.
pub fn bump_revision(text: &str) -> Result<String> {
    edit(text, "pack", |line| {
        let (name, value) = line.split_once('=')?;
        (name.trim() == "revision").then(|| format!("revision = {}", value.trim().parse::<u32>().unwrap_or(0) + 1))
    })
}

/// Replaces the first line of a table that `change` rewrites.
fn edit(text: &str, table: &str, change: impl Fn(&str) -> Option<String>) -> Result<String> {
    let header = format!("[{table}]");
    let mut inside = false;
    let mut done = false;
    let mut lines = Vec::new();
    for line in text.lines() {
        if line.starts_with('[') {
            inside = line.trim() == header;
        }
        match (inside && !done).then(|| change(line)).flatten() {
            Some(replaced) => {
                lines.push(replaced);
                done = true;
            }
            None => lines.push(line.to_owned()),
        }
    }
    if !done {
        bail!("no line to change in [{table}]");
    }
    Ok(lines.join("\n") + "\n")
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::{bump_revision, set_version};

    const MANIFEST: &str = "[pack]\nname = \"node\"\nrevision = 3\n\n[versions]\nnode = \"26\"\n\"@types/node\" = \"26.6.12\"\n";

    #[test]
    fn edits_one_line() {
        let text = set_version(MANIFEST, "@types/node", "26.7.0").unwrap();
        assert!(text.contains("\"@types/node\" = \"26.7.0\"\n"), "{text}");
        assert!(text.contains("node = \"26\"\n"));
        assert!(bump_revision(&text).unwrap().contains("revision = 4\n"));
        assert!(set_version(MANIFEST, "express", "5.4.0").is_err());
    }
}
