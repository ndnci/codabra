// cspell:ignore Prority
//! An open project, without the interface: its files, what the compiler makes of them, the
//! overview graph, the saved layout, and generation. Everything here is plain Rust, so it is
//! tested without a window.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::{Context, bail};
use codabra_compiler::{Compilation, Diagnostic};
use codabra_engine::{ChangeKind, ConflictReason, Pack};
use serde::{Deserialize, Serialize};

use crate::graph::{self, Graph};

/// Where the positions of the overview's nodes are kept, in the project.
const LAYOUT: &str = ".codabra/layout.json";

/// The state of every source file, to notice changes made outside the application.
pub type Stamp = Vec<(PathBuf, Option<SystemTime>, u64)>;

pub struct Workspace {
    pub root: PathBuf,
    /// The project's name, or its directory's when the project file cannot be read.
    pub name: String,
    /// Source files, relative to the root: the project file first.
    pub files: Vec<PathBuf>,
    pub compilation: Compilation,
    /// Targets as configured: name and pack.
    pub targets: Vec<TargetInfo>,
    pub graph: Graph,
    /// Positions moved by hand, by node id.
    pub positions: BTreeMap<String, (f32, f32)>,
    /// Problems that stopped loading the project (an unreadable directory, say).
    pub error: Option<String>,
    stamp: Stamp,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TargetInfo {
    pub name: String,
    pub pack: String,
    pub title: String,
    pub output: String,
    pub port: u16,
    pub database: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct LayoutFile {
    #[serde(default)]
    positions: BTreeMap<String, [f32; 2]>,
}

/// What opening a directory found.
pub enum Opened {
    Project(Workspace),
    /// A Codabra 0.2 project, converted: what changed.
    Migrated(Workspace, Vec<String>),
}

/// Opens the project in `dir` or above it, converting a Codabra 0.2 project first.
pub fn open(dir: &Path) -> anyhow::Result<Opened> {
    let dir = std::path::absolute(dir).with_context(|| format!("cannot read {}", dir.display()))?;
    if let Some(root) = codabra_config::find_root(&dir) {
        return Ok(Opened::Project(Workspace::load(&root)));
    }
    let Some(legacy) = dir.ancestors().find(|candidate| codabra_migrate::is_legacy(candidate)) else {
        bail!("{} is not a Codabra project: it has no codabra.yml", dir.display());
    };
    let migration = codabra_migrate::plan(legacy)?;
    migration.apply()?;
    let mut notes = vec![format!(
        "Converted from Codabra 0.2: {} written, {} removed.",
        count(migration.writes.len(), "file"),
        count(migration.removals.len(), "old file")
    )];
    notes.extend(migration.notes.iter().cloned());
    Ok(Opened::Migrated(Workspace::load(legacy), notes))
}

impl Workspace {
    /// Reads and compiles the project in `root`.
    pub fn load(root: &Path) -> Workspace {
        let mut workspace = Workspace {
            root: root.to_path_buf(),
            name: root.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_else(|| "project".into()),
            files: Vec::new(),
            compilation: Compilation { application: None, diagnostics: Vec::new() },
            targets: Vec::new(),
            graph: Graph::default(),
            positions: read_layout(root),
            error: None,
            stamp: Vec::new(),
        };
        workspace.reload();
        workspace
    }

    /// Reads every file again.
    pub fn reload(&mut self) {
        self.files = codabra_config::source_files(&self.root);
        self.stamp = stamp(&self.root, &self.files);
        match codabra_compiler::compile_dir(&self.root, &Pack::names(&self.root)) {
            Ok(compilation) => {
                self.error = None;
                self.set_compilation(compilation);
            }
            Err(error) => {
                self.error = Some(error.to_string());
                self.set_compilation(Compilation { application: None, diagnostics: Vec::new() });
            }
        }
        self.targets = match codabra_config::load(&self.root) {
            Ok(project) => {
                self.name = project.settings.name.clone();
                project
                    .settings
                    .targets
                    .iter()
                    .map(|(name, spec)| match codabra_engine::Target::resolve(&self.root, name, spec) {
                        Ok(target) => TargetInfo {
                            name: name.clone(),
                            pack: target.pack.name().to_owned(),
                            title: target.pack.manifest.pack.title.clone(),
                            output: target.output.clone(),
                            port: target.port,
                            database: spec
                                .database
                                .and_then(|database| serde_json::to_value(database).ok())
                                .and_then(|value| value.as_str().map(str::to_owned))
                                .unwrap_or_else(|| target.pack.manifest.pack.databases.first().cloned().unwrap_or_default()),
                        },
                        Err(_) => TargetInfo {
                            name: name.clone(),
                            pack: spec.target.clone().unwrap_or_else(|| name.clone()),
                            title: "unknown pack".into(),
                            output: spec.output.clone().unwrap_or_else(|| format!("apps/{name}")),
                            port: spec.port.unwrap_or_default(),
                            database: String::new(),
                        },
                    })
                    .collect()
            }
            // Keep the last known targets while a file does not parse.
            Err(_) => std::mem::take(&mut self.targets),
        };
    }

    /// Keeps a compilation, and the graph when it produced an application: while the project
    /// has errors, the overview shows the last valid state.
    pub fn set_compilation(&mut self, compilation: Compilation) {
        if let Some(application) = &compilation.application {
            let mut graph = graph::build(application);
            graph.place(&self.positions);
            self.graph = graph;
        }
        self.compilation = compilation;
    }

    /// Whether a source file changed on disk since the last read.
    pub fn changed_on_disk(&self) -> bool {
        let files = codabra_config::source_files(&self.root);
        files != self.files || stamp(&self.root, &files) != self.stamp
    }

    /// Compiles the project as it would be with the files of `unsaved` holding their text,
    /// without writing them.
    pub fn check(&self, unsaved: &[(PathBuf, String)]) -> Compilation {
        match self.check_in_copy(unsaved) {
            Ok(compilation) => compilation,
            Err(error) => Compilation {
                application: None,
                diagnostics: vec![Diagnostic {
                    severity: codabra_compiler::Severity::Error,
                    file: unsaved.first().map(|(file, _)| file.clone()).unwrap_or_default(),
                    line: None,
                    column: None,
                    path: String::new(),
                    message: format!("{error:#}"),
                    help: None,
                }],
            },
        }
    }

    fn check_in_copy(&self, unsaved: &[(PathBuf, String)]) -> anyhow::Result<Compilation> {
        let copy = Scratch::new()?;
        for source in &self.files {
            let to = copy.path.join(source);
            if let Some(parent) = to.parent() {
                fs::create_dir_all(parent)?;
            }
            match unsaved.iter().find(|(file, _)| file == source) {
                Some((_, text)) => fs::write(&to, text)?,
                None => {
                    fs::copy(self.root.join(source), &to).with_context(|| format!("cannot read {}", source.display()))?;
                }
            }
        }
        Ok(codabra_compiler::compile_dir(&copy.path, &Pack::names(&self.root))?)
    }

    /// Where the node `id` of the overview is declared: a source file and a line, from 0.
    pub fn locate(&self, id: &str) -> Option<(PathBuf, usize)> {
        let (kind, name) = id.split_once(':')?;
        let sections: &[&str] = match kind {
            "model" => &["models"],
            "api" => &["resources", "models"],
            "function" => &["functions"],
            _ => return None,
        };
        for section in sections {
            for file in &self.files {
                let Ok(text) = fs::read_to_string(self.root.join(file)) else { continue };
                let mut current = "";
                for (index, line) in text.lines().enumerate() {
                    if !line.starts_with([' ', '#']) && !line.trim().is_empty() {
                        current = line.split(':').next().unwrap_or_default().trim();
                    } else if current == *section {
                        let key = line.trim_start();
                        let indent = line.len() - key.len();
                        if indent > 0
                            && key.split(':').next().map(|key| key.trim().trim_matches(['"', '\''])) == Some(name)
                            && key.contains(':')
                        {
                            return Some((file.clone(), index));
                        }
                    }
                }
            }
        }
        None
    }

    /// Writes `text` to the source file `file`.
    pub fn save(&mut self, file: &Path, text: &str) -> anyhow::Result<()> {
        let path = self.root.join(file);
        fs::write(&path, text).with_context(|| format!("cannot write {}", path.display()))?;
        self.reload();
        Ok(())
    }

    /// Creates a new specification file under the first included directory.
    pub fn new_file(&mut self, name: &str) -> anyhow::Result<PathBuf> {
        let name = name.trim();
        if name.is_empty() || name.contains(['/', '\\']) || name.starts_with('.') {
            bail!("give a file name without a directory, such as orders.yml");
        }
        let name = if name.ends_with(".yml") || name.ends_with(".yaml") { name.to_owned() } else { format!("{name}.yml") };
        let directory = self
            .files
            .iter()
            .skip(1)
            .filter_map(|file| file.components().next())
            .map(|first| PathBuf::from(first.as_os_str()))
            .next()
            .unwrap_or_else(|| PathBuf::from(codabra_config::DEFAULT_INCLUDE));
        let file = directory.join(&name);
        let path = self.root.join(&file);
        if path.exists() {
            bail!("{} already exists", file.display());
        }
        fs::create_dir_all(path.parent().unwrap_or(&self.root))?;
        fs::write(&path, "# yaml-language-server: $schema=https://ndnci.github.io/codabra/schemas/spec.schema.json\n")
            .with_context(|| format!("cannot write {}", path.display()))?;
        self.reload();
        Ok(file)
    }

    /// Generates the project's targets, or only `only`.
    pub fn generate(&mut self, only: &[String], force: bool) -> anyhow::Result<Generated> {
        self.reload();
        let Some(application) = &self.compilation.application else {
            bail!("the project has errors: fix them before generating");
        };
        let project = codabra_config::load(&self.root)?;
        if project.settings.targets.is_empty() {
            bail!("the project declares no target: add one first");
        }
        let plan = codabra_engine::generate(codabra_engine::Request {
            root: &self.root,
            application,
            targets: &project.settings.targets,
            only,
            force,
        })?;
        if !plan.conflicts.is_empty() {
            return Ok(Generated::Conflicts(
                plan.conflicts
                    .iter()
                    .map(|conflict| {
                        let reason = match conflict.reason {
                            ConflictReason::Edited => "was edited by hand since it was generated",
                            ConflictReason::NotGenerated => "exists and was not written by Codabra",
                        };
                        format!("{} {reason}", conflict.path)
                    })
                    .collect(),
            ));
        }
        plan.apply(&self.root)?;
        Ok(Generated::Done {
            created: plan.count(ChangeKind::Create),
            updated: plan.count(ChangeKind::Update),
            deleted: plan.count(ChangeKind::Delete),
            unchanged: plan.count(ChangeKind::Unchanged),
            kept: plan.kept.clone(),
        })
    }

    /// Adds a target from `pack`, then generates it.
    pub fn add_target(&mut self, pack: &str) -> anyhow::Result<String> {
        let new = codabra_cli::scaffold::NewTarget { pack, name: None, output: None, port: None };
        let name = codabra_cli::scaffold::add_target(&self.root, &new)?;
        self.reload();
        Ok(name)
    }

    /// Keeps a node where it was put.
    pub fn move_node(&mut self, id: &str, x: f32, y: f32) {
        self.positions.insert(id.to_owned(), (x, y));
        if let Some(node) = self.graph.nodes.iter_mut().find(|node| node.id == id) {
            node.x = x;
            node.y = y;
        }
    }

    /// Forgets the positions moved by hand.
    pub fn reset_layout(&mut self) -> anyhow::Result<()> {
        self.positions.clear();
        if let Some(application) = &self.compilation.application {
            self.graph = graph::build(application);
        }
        let path = self.root.join(LAYOUT);
        if path.exists() {
            fs::remove_file(&path).with_context(|| format!("cannot remove {}", path.display()))?;
        }
        Ok(())
    }

    pub fn save_layout(&self) -> anyhow::Result<()> {
        let path = self.root.join(LAYOUT);
        // Only the nodes that still exist: a removed model does not leave its position behind.
        let positions = self
            .positions
            .iter()
            .filter(|(id, _)| self.graph.node(id).is_some())
            .map(|(id, (x, y))| (id.clone(), [x.round(), y.round()]))
            .collect();
        let mut text = serde_json::to_string_pretty(&LayoutFile { positions })?;
        text.push('\n');
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&path, text).with_context(|| format!("cannot write {}", path.display()))
    }

    /// Errors and warnings of the last compilation.
    pub fn counts(&self) -> (usize, usize) {
        let errors = self.compilation.diagnostics.iter().filter(|diagnostic| diagnostic.is_error()).count();
        (errors, self.compilation.diagnostics.len() - errors)
    }
}

/// What a generation did.
pub enum Generated {
    Done {
        created: usize,
        updated: usize,
        deleted: usize,
        unchanged: usize,
        kept: Vec<String>,
    },
    /// Files that stop it unless it is forced.
    Conflicts(Vec<String>),
}

impl Generated {
    pub fn summary(&self) -> String {
        match self {
            Generated::Done { created, updated, deleted, unchanged, .. } => {
                let parts: Vec<String> = [(created, "created"), (updated, "updated"), (deleted, "deleted"), (unchanged, "unchanged")]
                    .into_iter()
                    .filter(|(n, _)| **n > 0)
                    .map(|(n, label)| format!("{n} {label}"))
                    .collect();
                if parts.is_empty() { "Generated: no file.".into() } else { format!("Generated: {}.", parts.join(", ")) }
            }
            Generated::Conflicts(files) => format!("{} would be overwritten.", count(files.len(), "file")),
        }
    }
}

fn count(n: usize, name: &str) -> String {
    format!("{n} {name}{}", if n == 1 { "" } else { "s" })
}

fn read_layout(root: &Path) -> BTreeMap<String, (f32, f32)> {
    fs::read_to_string(root.join(LAYOUT))
        .ok()
        .and_then(|text| serde_json::from_str::<LayoutFile>(&text).ok())
        .map(|layout| layout.positions.into_iter().map(|(id, [x, y])| (id, (x, y))).collect())
        .unwrap_or_default()
}

fn stamp(root: &Path, files: &[PathBuf]) -> Stamp {
    files
        .iter()
        .map(|file| {
            let metadata = fs::metadata(root.join(file)).ok();
            (file.clone(), metadata.as_ref().and_then(|m| m.modified().ok()), metadata.map_or(0, |m| m.len()))
        })
        .collect()
}

/// A directory of its own under the system's temporary directory, removed when dropped.
struct Scratch {
    path: PathBuf,
}

impl Scratch {
    fn new() -> anyhow::Result<Scratch> {
        use std::sync::atomic::{AtomicU32, Ordering};
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let path = std::env::temp_dir().join(format!("codabra-desktop-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        if path.exists() {
            fs::remove_dir_all(&path)?;
        }
        fs::create_dir_all(&path).with_context(|| format!("cannot create {}", path.display()))?;
        Ok(Scratch { path })
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project() -> (PathBuf, Scratch) {
        let scratch = Scratch::new().unwrap();
        let dir = scratch.path.join("shop");
        codabra_cli::scaffold::create(&dir, &["node".to_owned()]).unwrap();
        (dir, scratch)
    }

    #[test]
    fn opens_a_new_project_and_draws_it() {
        let (dir, _scratch) = project();
        let Opened::Project(workspace) = open(&dir.join("codabra")).unwrap() else { panic!("a current project") };
        assert_eq!(workspace.root, dir);
        assert_eq!(workspace.name, "shop");
        assert_eq!(workspace.counts(), (0, 0), "{:?}", workspace.compilation.diagnostics);
        assert!(workspace.graph.node("model:Task").is_some());
        assert_eq!(workspace.targets[0].pack, "node");
        let files: Vec<String> = workspace.files.iter().map(|file| codabra_config::portable(file)).collect();
        assert_eq!(files, ["codabra.yml", "codabra/tasks.yml"]);
    }

    #[test]
    fn checks_unsaved_text_without_writing_it() {
        let (dir, _scratch) = project();
        let workspace = Workspace::load(&dir);
        let file = PathBuf::from("codabra/tasks.yml");
        let before = fs::read_to_string(dir.join(&file)).unwrap();
        let broken = before.replace("type: Priority", "type: Prority");
        let compilation = workspace.check(&[(file.clone(), broken)]);
        assert!(compilation.has_errors());
        let diagnostic = compilation.diagnostics.iter().find(|d| d.is_error()).unwrap();
        assert_eq!(diagnostic.file, file);
        assert!(diagnostic.line.is_some());
        assert_eq!(fs::read_to_string(dir.join(&file)).unwrap(), before, "the file on disk is untouched");
        assert!(!workspace.check(&[(file.clone(), before)]).has_errors());
        assert_eq!(workspace.locate("model:Task"), Some((file.clone(), 5)));
        assert_eq!(workspace.locate("api:Task").map(|(_, line)| line), Some(30));
        assert_eq!(workspace.locate("model:Nothing"), None);
    }

    #[test]
    fn keeps_the_last_graph_while_the_project_has_errors() {
        let (dir, _scratch) = project();
        let mut workspace = Workspace::load(&dir);
        let file = PathBuf::from("codabra/tasks.yml");
        let text = fs::read_to_string(dir.join(&file)).unwrap();
        workspace.save(&file, &text.replace("type: Priority", "type: Prority")).unwrap();
        assert!(workspace.compilation.has_errors());
        assert!(workspace.graph.node("model:Task").is_some());
    }

    #[test]
    fn notices_changes_on_disk() {
        let (dir, _scratch) = project();
        let workspace = Workspace::load(&dir);
        assert!(!workspace.changed_on_disk());
        fs::write(dir.join("codabra/more.yml"), "enums:\n  Size: [s, m]\n").unwrap();
        assert!(workspace.changed_on_disk());
    }

    #[test]
    fn generates_then_finds_nothing_to_do() {
        let (dir, _scratch) = project();
        let mut workspace = Workspace::load(&dir);
        let Generated::Done { created, .. } = workspace.generate(&[], false).unwrap() else { panic!("no conflict") };
        assert!(created > 5);
        let Generated::Done { created, updated, deleted, .. } = workspace.generate(&[], false).unwrap() else { panic!("no conflict") };
        assert_eq!((created, updated, deleted), (0, 0, 0));
    }

    #[test]
    fn saves_and_resets_the_layout() {
        let (dir, _scratch) = project();
        let mut workspace = Workspace::load(&dir);
        workspace.move_node("model:Task", 900., -50.);
        workspace.move_node("model:Gone", 1., 1.);
        workspace.save_layout().unwrap();
        let reopened = Workspace::load(&dir);
        let task = reopened.graph.node("model:Task").unwrap();
        assert_eq!((task.x, task.y), (900., -50.));
        let saved = fs::read_to_string(dir.join(LAYOUT)).unwrap();
        assert!(!saved.contains("Gone"), "{saved}");
        workspace.reset_layout().unwrap();
        assert!(!dir.join(LAYOUT).exists());
    }

    #[test]
    fn adds_a_file_and_a_target() {
        let (dir, _scratch) = project();
        let mut workspace = Workspace::load(&dir);
        let file = workspace.new_file("orders").unwrap();
        assert_eq!(codabra_config::portable(&file), "codabra/orders.yml");
        assert!(workspace.new_file("orders.yml").is_err());
        assert!(workspace.new_file("../x").is_err());
        let name = workspace.add_target("go").unwrap();
        assert_eq!(name, "go");
        assert_eq!(workspace.targets.len(), 2);
    }
}
