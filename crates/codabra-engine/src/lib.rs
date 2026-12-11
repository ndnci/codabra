//! Generates the applications of a Codabra project.
//!
//! For each target of the project, the engine loads its pack ([`pack`]), checks that the pack
//! can render everything the application uses ([`capability`]), renders the pack's templates
//! with the application ([`context`], [`render`]) and compares the result with the files on
//! disk ([`sync`]). Nothing is written until the resulting [`Plan`] is applied.

pub mod capability;
pub mod context;
pub mod names;
pub mod pack;
pub mod render;
pub mod sync;

use std::io;
use std::path::{Path, PathBuf};

use codabra_config::TargetSpec;
use codabra_ir::{Application, IR_VERSION};

pub use capability::Unsupported;
pub use pack::Pack;
pub use sync::{Change, ChangeKind, Conflict, ConflictReason, Plan, TargetOutput};

#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error("there is no target pack `{name}` (available: {})", available.join(", "))]
    UnknownPack { name: String, available: Vec<String> },
    #[error("the target pack {pack} is invalid: {message}")]
    InvalidPack { pack: String, message: String },
    #[error("the target pack {pack} reads version {expected} of the application model, and this Codabra writes version {actual}")]
    IrVersion { pack: String, expected: u32, actual: u32 },
    #[error("target {target}: the {pack} pack does not support the database {database} (supported: {})", supported.join(", "))]
    Database { target: String, pack: String, database: String, supported: Vec<String> },
    #[error("target {target}: the {pack} pack cannot generate:{}", describe_unsupported(items))]
    Unsupported { target: String, pack: String, items: Vec<Unsupported> },
    #[error("the target pack {pack} failed on {file}: {message}")]
    Template { pack: String, file: String, message: String },
    #[error("{path} is written by both the target {first} and the target {second}")]
    Overlap { path: String, first: String, second: String },
    #[error("cannot read {}: {message}", path.display())]
    Manifest { path: PathBuf, message: String },
    #[error("{}: {source}", path.display())]
    Io { path: PathBuf, source: io::Error },
}

impl EngineError {
    pub(crate) fn io(path: impl Into<PathBuf>, source: io::Error) -> EngineError {
        EngineError::Io { path: path.into(), source }
    }
}

fn describe_unsupported(items: &[Unsupported]) -> String {
    items.iter().map(|item| format!("\n  - {} (in {})", item.feature, item.at)).collect()
}

/// What to generate.
#[derive(Debug, Clone, Copy)]
pub struct Request<'a> {
    pub root: &'a Path,
    pub application: &'a Application,
    /// Every target of the project, in configuration order.
    pub targets: &'a [(String, TargetSpec)],
    /// The targets to generate; all of them when empty.
    pub only: &'a [String],
    /// Overwrite files edited by hand or not written by Codabra.
    pub force: bool,
}

/// Renders the requested targets and plans the changes on disk.
pub fn generate(request: Request<'_>) -> Result<Plan, EngineError> {
    let mut outputs = Vec::new();
    for (name, spec) in request.targets {
        if !request.only.is_empty() && !request.only.contains(name) {
            continue;
        }
        outputs.push(render_target(request.root, request.application, name, spec)?);
    }
    let configured: Vec<String> = request.targets.iter().map(|(name, _)| name.clone()).collect();
    sync::plan(request.root, &outputs, &configured, request.force)
}

/// Renders one target.
pub fn render_target(root: &Path, application: &Application, name: &str, spec: &TargetSpec) -> Result<TargetOutput, EngineError> {
    let pack_name = spec.target.as_deref().unwrap_or(name);
    let pack = Pack::find(root, pack_name)?;
    let info = &pack.manifest.pack;
    if info.ir_version != IR_VERSION {
        return Err(EngineError::IrVersion { pack: pack_name.into(), expected: info.ir_version, actual: IR_VERSION });
    }
    let database = match spec.database {
        Some(database) => serde_json::to_value(database).ok().and_then(|value| value.as_str().map(str::to_owned)).unwrap_or_default(),
        None => info.databases[0].clone(),
    };
    if !info.databases.contains(&database) {
        return Err(EngineError::Database { target: name.into(), pack: pack_name.into(), database, supported: info.databases.clone() });
    }
    let unsupported = capability::check(application, &pack.manifest.capabilities);
    if !unsupported.is_empty() {
        return Err(EngineError::Unsupported { target: name.into(), pack: pack_name.into(), items: unsupported });
    }
    let output = output_dir(name, spec);
    let target = context::TargetInfo {
        name: name.into(),
        pack: pack_name.into(),
        output: output.clone(),
        database,
        port: spec.port.unwrap_or(info.default_port),
        options: spec.options.iter().map(|(key, value)| (key.clone(), value.clone())).collect(),
    };
    let names = names::Names::new(&pack.manifest.naming);
    let context = context::build(application, &target, &pack.manifest.versions, &names);
    let files = render::render(&pack, &context)?;
    Ok(TargetOutput { name: name.into(), pack: pack_name.into(), revision: info.revision, output, files })
}

/// The output directory of a target, relative to the project root, with `/` separators.
fn output_dir(name: &str, spec: &TargetSpec) -> String {
    spec.output.clone().unwrap_or_else(|| format!("apps/{name}")).replace('\\', "/").trim_end_matches('/').to_owned()
}

/// A target of a project as the commands that build and run it see it.
#[derive(Debug, Clone)]
pub struct Target {
    pub name: String,
    pub pack: Pack,
    /// Output directory, relative to the project root, with `/` separators.
    pub output: String,
    pub port: u16,
}

impl Target {
    /// Finds the pack of a target and where it writes.
    pub fn resolve(root: &Path, name: &str, spec: &TargetSpec) -> Result<Target, EngineError> {
        let pack = Pack::find(root, spec.target.as_deref().unwrap_or(name))?;
        let port = spec.port.unwrap_or(pack.manifest.pack.default_port);
        Ok(Target { name: name.into(), output: output_dir(name, spec), port, pack })
    }

    /// The pack's command `name` (`install`, `dev`, `build`, `test`), with `{{ target.port }}`
    /// and `{{ versions.x }}` filled in; `None` when the pack has no such command.
    pub fn command(&self, name: &str) -> Result<Option<String>, EngineError> {
        let Some(command) = self.pack.manifest.commands.get(name) else {
            return Ok(None);
        };
        let context = minijinja::context! {
            target => minijinja::context! { name => &self.name, port => self.port, output => &self.output },
            versions => minijinja::Value::from_pairs(self.pack.manifest.versions.clone()),
        };
        minijinja::Environment::new()
            .render_str(command, context)
            .map(Some)
            .map_err(|error| EngineError::InvalidPack { pack: self.pack.name().into(), message: format!("commands.{name}: {error}") })
    }
}
