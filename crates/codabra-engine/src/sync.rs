//! Keeps generated files in sync with what the packs render, without ever leaving a dead file.
//!
//! `.codabra/manifest.json` records, for each target, every file Codabra wrote and the hash of
//! its content. On the next generation, a file in the manifest that the packs no longer render
//! is deleted, unless it was edited by hand since: then it is kept and reported. A generated
//! file edited by hand, or a file Codabra did not write at a path it now renders, is a conflict
//! that stops the generation unless it is forced. Files a pack hands over to the user are
//! written once and never touched again.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::EngineError;
use crate::pack::Owner;
use crate::render::RenderedFile;

/// Path of the manifest, relative to the project root.
pub const MANIFEST: &str = ".codabra/manifest.json";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    /// Version of Codabra that wrote the manifest.
    pub codabra: String,
    pub targets: BTreeMap<String, TargetRecord>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TargetRecord {
    pub pack: String,
    pub revision: u32,
    pub output: String,
    /// Generated files, relative to the project root, with the SHA-256 of their content.
    pub files: BTreeMap<String, String>,
    /// Files written once and handed over to the user.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub user_files: BTreeSet<String>,
}

impl Manifest {
    pub fn read(root: &Path) -> Result<Manifest, EngineError> {
        let path = root.join(MANIFEST);
        match fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str(&text).map_err(|error| EngineError::Manifest { path, message: error.to_string() }),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Manifest::default()),
            Err(error) => Err(EngineError::io(path, error)),
        }
    }
}

/// What one target renders.
#[derive(Debug, Clone)]
pub struct TargetOutput {
    pub name: String,
    pub pack: String,
    pub revision: u32,
    /// Output directory, relative to the project root, with `/` separators.
    pub output: String,
    pub files: Vec<RenderedFile>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeKind {
    Create,
    Update,
    Delete,
    Unchanged,
    /// A user-owned file that already exists.
    Skip,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    /// Relative to the project root.
    pub path: String,
    pub kind: ChangeKind,
    pub target: String,
    content: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictReason {
    /// A generated file was edited since Codabra wrote it.
    Edited,
    /// A file Codabra did not write is in the way.
    NotGenerated,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conflict {
    pub path: String,
    pub reason: ConflictReason,
}

/// The changes a generation makes.
#[derive(Debug, Clone)]
pub struct Plan {
    pub changes: Vec<Change>,
    /// Files that stop the generation unless it is forced (they are then overwritten).
    pub conflicts: Vec<Conflict>,
    /// Files no longer generated but edited by hand: left in place, out of the manifest.
    pub kept: Vec<String>,
    manifest: Manifest,
}

impl Plan {
    pub fn count(&self, kind: ChangeKind) -> usize {
        self.changes.iter().filter(|change| change.kind == kind).count()
    }

    /// Writes and deletes files, then the manifest.
    pub fn apply(&self, root: &Path) -> Result<(), EngineError> {
        for change in &self.changes {
            let path = root.join(&change.path);
            match change.kind {
                ChangeKind::Create | ChangeKind::Update => {
                    if let Some(parent) = path.parent() {
                        fs::create_dir_all(parent).map_err(|error| EngineError::io(parent, error))?;
                    }
                    fs::write(&path, change.content.as_deref().unwrap_or_default()).map_err(|error| EngineError::io(&path, error))?;
                }
                ChangeKind::Delete => {
                    match fs::remove_file(&path) {
                        Ok(()) => {}
                        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                        Err(error) => return Err(EngineError::io(&path, error)),
                    }
                    remove_empty_parents(root, &path);
                }
                ChangeKind::Unchanged | ChangeKind::Skip => {}
            }
        }
        let manifest_path = root.join(MANIFEST);
        if self.manifest.targets.is_empty() {
            if manifest_path.exists() {
                fs::remove_file(&manifest_path).map_err(|error| EngineError::io(&manifest_path, error))?;
                remove_empty_parents(root, &manifest_path);
            }
            return Ok(());
        }
        if let Some(parent) = manifest_path.parent() {
            fs::create_dir_all(parent).map_err(|error| EngineError::io(parent, error))?;
        }
        let mut text = serde_json::to_string_pretty(&self.manifest)
            .map_err(|error| EngineError::Manifest { path: manifest_path.clone(), message: error.to_string() })?;
        text.push('\n');
        fs::write(&manifest_path, text).map_err(|error| EngineError::io(&manifest_path, error))
    }
}

/// Compares what the targets in `outputs` render with the files on disk and the manifest.
/// Targets of the manifest that are not in `configured` any more lose all their files; the
/// others that are not in `outputs` are left as they are.
pub fn plan(root: &Path, outputs: &[TargetOutput], configured: &[String], force: bool) -> Result<Plan, EngineError> {
    let previous = Manifest::read(root)?;
    let mut manifest = Manifest { codabra: env!("CARGO_PKG_VERSION").into(), targets: BTreeMap::new() };
    let mut changes = Vec::new();
    let mut conflicts = Vec::new();
    let mut kept = Vec::new();
    let mut claimed: BTreeMap<String, String> = BTreeMap::new();

    for (name, record) in &previous.targets {
        let regenerated = outputs.iter().any(|output| &output.name == name);
        if !regenerated && configured.contains(name) {
            manifest.targets.insert(name.clone(), record.clone());
            for path in record.files.keys().chain(&record.user_files) {
                claimed.insert(path.clone(), name.clone());
            }
        }
    }

    for output in outputs {
        let before = previous.targets.get(&output.name);
        let mut record = TargetRecord {
            pack: output.pack.clone(),
            revision: output.revision,
            output: output.output.clone(),
            files: BTreeMap::new(),
            user_files: BTreeSet::new(),
        };
        for file in &output.files {
            let path = join(&output.output, &file.path);
            if let Some(other) = claimed.insert(path.clone(), output.name.clone()) {
                return Err(EngineError::Overlap { path, first: other, second: output.name.clone() });
            }
            let on_disk = read_hash(&root.join(&path))?;
            if file.owner == Owner::User {
                record.user_files.insert(path.clone());
                let kind = if on_disk.is_some() { ChangeKind::Skip } else { ChangeKind::Create };
                changes.push(Change { path, kind, target: output.name.clone(), content: Some(file.content.clone()) });
                continue;
            }
            let hash = hash(&file.content);
            let recorded = before.and_then(|record| record.files.get(&path)).or_else(|| recorded_elsewhere(&previous, &path));
            let kind = match (&on_disk, recorded) {
                (None, _) => ChangeKind::Create,
                (Some(disk), _) if *disk == hash => ChangeKind::Unchanged,
                (Some(disk), Some(recorded)) if disk == recorded => ChangeKind::Update,
                (Some(_), recorded) => {
                    let reason = if recorded.is_some() { ConflictReason::Edited } else { ConflictReason::NotGenerated };
                    conflicts.push(Conflict { path: path.clone(), reason });
                    ChangeKind::Update
                }
            };
            record.files.insert(path.clone(), hash);
            changes.push(Change { path, kind, target: output.name.clone(), content: Some(file.content.clone()) });
        }
        manifest.targets.insert(output.name.clone(), record);
    }

    // Files of the previous manifest that nothing renders any more.
    for (name, record) in &previous.targets {
        if manifest.targets.get(name).is_some_and(|kept| kept == record) {
            continue;
        }
        for (path, recorded) in &record.files {
            if claimed.contains_key(path) {
                continue;
            }
            match read_hash(&root.join(path))? {
                None => {}
                Some(disk) if &disk == recorded => {
                    changes.push(Change { path: path.clone(), kind: ChangeKind::Delete, target: name.clone(), content: None });
                }
                Some(_) => kept.push(path.clone()),
            }
        }
    }

    if force {
        conflicts.clear();
    }
    Ok(Plan { changes, conflicts, kept, manifest })
}

fn recorded_elsewhere<'a>(manifest: &'a Manifest, path: &str) -> Option<&'a String> {
    manifest.targets.values().find_map(|record| record.files.get(path))
}

fn join(output: &str, path: &str) -> String {
    let output = output.trim_matches('/');
    if output.is_empty() || output == "." { path.to_owned() } else { format!("{output}/{path}") }
}

/// SHA-256 of a text, with line endings normalized so that a checkout with CRLF endings does
/// not look edited.
pub fn hash(text: &str) -> String {
    let digest = Sha256::digest(text.replace("\r\n", "\n").as_bytes());
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn read_hash(path: &Path) -> Result<Option<String>, EngineError> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(hash(&String::from_utf8_lossy(&bytes)))),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(EngineError::io(path, error)),
    }
}

/// Removes the directories left empty by a deletion, up to the project root.
fn remove_empty_parents(root: &Path, path: &Path) {
    let mut dir: Option<PathBuf> = path.parent().map(Path::to_path_buf);
    while let Some(current) = dir {
        if current == root || !current.starts_with(root) || fs::remove_dir(&current).is_err() {
            break;
        }
        dir = current.parent().map(Path::to_path_buf);
    }
}
