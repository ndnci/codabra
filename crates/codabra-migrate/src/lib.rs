//! Converts projects written for Codabra 0.2 to the current format.
//!
//! [`plan`] reads an old project (`codabra.json` and `config/*/*.json`) and computes the new
//! files, the old files to remove and notes about what changed in meaning. Nothing is written
//! until [`Migration::apply`], so a dry run shows exactly what will happen. Once applied, no
//! file of the old format remains: the old configuration, the JSON schemas the old CLI copied
//! into the project, and the directories they leave empty are removed.

mod convert;
mod legacy;
mod yaml;

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use codabra_config::schema;
use walkdir::WalkDir;

pub use legacy::is_legacy;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{} is not a Codabra 0.2 project (no codabra.json or config/ with Codabra files)", .0.display())]
    NotLegacy(PathBuf),
    #[error("{} already has a codabra.yml: it has been migrated", .0.display())]
    AlreadyMigrated(PathBuf),
    #[error("{} already exists and would be overwritten", .0.display())]
    Conflict(PathBuf),
    #[error("{}: {message}", codabra_config::portable(file))]
    Invalid { file: PathBuf, message: String },
    #[error("cannot read {}: {source}", path.display())]
    Io { path: PathBuf, source: io::Error },
}

/// What migrating a project does.
#[derive(Debug)]
pub struct Migration {
    pub root: PathBuf,
    /// Files to write, relative to the root, with their content.
    pub writes: Vec<(PathBuf, String)>,
    /// Old files to remove, relative to the root.
    pub removals: Vec<PathBuf>,
    /// Changes of meaning worth reading, in the order they were found.
    pub notes: Vec<String>,
}

/// The README the old `codabra create` wrote in `config/`; removed only if left unchanged.
const LEGACY_README: &str = "# Config\n\nPlace your Codabra configuration files here.\n\n## Structure\n\n```\nconfig/\n├── models/    ← Data models\n├── routes/    ← API & page routes\n├── views/     ← Declarative UI\n├── functions/ ← Reusable logic\n├── events/    ← Lifecycle hooks\n└── voters/    ← Authorization rules\n```\n";

/// Plans the migration of the project at `root`.
pub fn plan(root: &Path) -> Result<Migration, Error> {
    if codabra_config::project_file(root).is_some() {
        return Err(Error::AlreadyMigrated(root.to_path_buf()));
    }
    if !is_legacy(root) {
        return Err(Error::NotLegacy(root.to_path_buf()));
    }
    let project = legacy::read(root)?;
    let converted = convert::convert(&project, root);

    let mut writes = Vec::new();
    let project_value = serde_json::to_value(&converted.project).unwrap_or_default();
    writes.push((PathBuf::from("codabra.yml"), format!("{}\n{}", schema::modeline(schema::PROJECT_SCHEMA), yaml::to_yaml(&project_value))));
    for (path, document) in &converted.documents {
        let value = serde_json::to_value(document).unwrap_or_default();
        writes.push((path.clone(), format!("{}\n{}", schema::modeline(schema::DOCUMENT_SCHEMA), yaml::to_yaml(&value))));
    }
    for (path, _) in &writes {
        if root.join(path).exists() {
            return Err(Error::Conflict(root.join(path)));
        }
    }

    let mut removals = project.files.clone();
    let readme = Path::new(legacy::CONFIG_DIR).join("README.md");
    if fs::read_to_string(root.join(&readme)).is_ok_and(|text| text.replace("\r\n", "\n") == LEGACY_README) {
        removals.push(readme);
    }
    let schemas = root.join(legacy::SCHEMAS_DIR);
    if schemas.is_dir() {
        for entry in
            WalkDir::new(&schemas).sort_by_file_name().into_iter().filter_map(Result::ok).filter(|entry| entry.file_type().is_file())
        {
            if entry.file_name().to_string_lossy().ends_with(".schema.json") {
                removals.push(entry.path().strip_prefix(root).unwrap_or(entry.path()).to_path_buf());
            }
        }
    }

    let mut notes = converted.notes;
    if let Some((path, content)) = editor_settings(root, &mut notes) {
        writes.push((path, content));
    }
    Ok(Migration { root: root.to_path_buf(), writes, removals, notes })
}

/// `.vscode/settings.json` without the entries for the old schemas, when it has some.
fn editor_settings(root: &Path, notes: &mut Vec<String>) -> Option<(PathBuf, String)> {
    let path = PathBuf::from(".vscode/settings.json");
    let text = fs::read_to_string(root.join(&path)).ok()?;
    let Ok(mut settings) = serde_json::from_str::<serde_json::Value>(&text) else {
        if text.contains(".codabra/schemas") {
            notes.push(".vscode/settings.json mentions the old schemas but could not be read as JSON: remove those entries by hand".into());
        }
        return None;
    };
    let map = settings.as_object_mut()?;
    let schemas = map.get_mut("json.schemas")?.as_array_mut()?;
    let before = schemas.len();
    schemas.retain(|entry| !entry.get("url").and_then(|url| url.as_str()).is_some_and(|url| url.contains(".codabra/schemas")));
    if schemas.len() == before {
        return None;
    }
    if schemas.is_empty() {
        map.remove("json.schemas");
    }
    notes.push(
        ".vscode/settings.json: the entries for the old schemas are removed; the new files name their schema on their first line".into(),
    );
    let mut content = serde_json::to_string_pretty(&settings).ok()?;
    content.push('\n');
    Some((path, content))
}

impl Migration {
    /// Writes the new files, then removes the old ones and the directories left empty.
    pub fn apply(&self) -> Result<(), Error> {
        let io_error = |path: &Path| {
            let path = path.to_path_buf();
            move |source| Error::Io { path, source }
        };
        for (relative, content) in &self.writes {
            let path = self.root.join(relative);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).map_err(io_error(parent))?;
            }
            fs::write(&path, content).map_err(io_error(&path))?;
        }
        for relative in &self.removals {
            let path = self.root.join(relative);
            match fs::remove_file(&path) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(Error::Io { path, source: error }),
                _ => {}
            }
            self.remove_empty_parents(relative);
        }
        Ok(())
    }

    fn remove_empty_parents(&self, relative: &Path) {
        for ancestor in relative.ancestors().skip(1) {
            if ancestor.as_os_str().is_empty() {
                break;
            }
            // Fails, and stops, at the first directory that is not empty.
            if fs::remove_dir(self.root.join(ancestor)).is_err() {
                break;
            }
        }
    }
}

/// Directories below `dir` that hold an old project, skipping dependencies, build output and
/// hidden directories.
pub fn find_legacy_projects(dir: &Path) -> Vec<PathBuf> {
    const SKIPPED: [&str; 6] = ["node_modules", "target", "vendor", "dist", "build", "out"];
    let mut found = Vec::new();
    let walker = WalkDir::new(dir).sort_by_file_name().into_iter().filter_entry(|entry| {
        let name = entry.file_name().to_string_lossy();
        entry.depth() == 0 || (entry.file_type().is_dir() && !name.starts_with('.') && !SKIPPED.contains(&name.as_ref()))
    });
    for entry in walker.filter_map(Result::ok) {
        if is_legacy(entry.path()) && codabra_config::project_file(entry.path()).is_none() {
            found.push(entry.into_path());
        }
    }
    found
}
