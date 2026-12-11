//! Target packs: how an application maps to one language or framework.
//!
//! A pack is a directory with a `target.toml` manifest and a `templates/` directory. The
//! manifest pins the versions of the language and libraries, declares what the pack can
//! render (its capabilities), maps Codabra types to the language's types and lists the files
//! to write. Templates are MiniJinja templates rendered with the context of [`crate::context`].
//!
//! Packs ship inside the `codabra` binary; a project can add or replace one with a directory
//! `.codabra/targets/<name>/`.
//!
//! A pack can extend another (`[pack] extends = "node"`): it starts from the base pack's
//! manifest, its own tables and keys replacing the base's one by one (arrays as a whole), and
//! from the base pack's templates, its own replacing those with the same path.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use include_dir::{Dir, include_dir};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

use crate::EngineError;

static BUILTIN: Dir<'static> = include_dir!("$CARGO_MANIFEST_DIR/../../targets");

/// Directory of a project's own packs, relative to the project root.
pub const LOCAL_PACKS: &str = ".codabra/targets";

/// How many packs a chain of `extends` may cross, which also stops cycles.
const MAX_EXTENDS: usize = 8;

/// A loaded pack.
#[derive(Debug, Clone)]
pub struct Pack {
    pub manifest: Manifest,
    /// Files of `templates/`, by path relative to it, with `/` separators.
    pub templates: BTreeMap<String, String>,
    pub origin: Origin,
}

/// Where a pack comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origin {
    /// Shipped inside the binary.
    Builtin,
    /// A project directory that adds or replaces a pack.
    Local(PathBuf),
}

/// `target.toml`.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub pack: Info,
    /// Versions of the language, framework and libraries the generated code uses. Templates
    /// read them as `versions`; `cargo xtask targets update` keeps them current.
    #[serde(default)]
    pub versions: IndexMap<String, String>,
    /// Where `cargo xtask targets update` finds the latest release of each version, by key:
    /// `npm:<package>`, `packagist:<package>`, `go:<module>`, `endoflife:<product>` (the latest
    /// cycle) or `github:<owner>/<repo>` (the latest release).
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub sources: IndexMap<String, String>,
    #[serde(default)]
    pub naming: Naming,
    /// Type tables, by name: `{{ field.type | type("go") }}`. See [`crate::types`].
    #[serde(default)]
    pub types: IndexMap<String, IndexMap<String, String>>,
    pub capabilities: Capabilities,
    /// Commands run in the output directory, by name: `install`, `dev`, `build`, `test`.
    #[serde(default)]
    pub commands: IndexMap<String, String>,
    #[serde(default)]
    pub output: Output,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check: Option<Check>,
    /// Lock files that `cargo xtask targets update` regenerates when versions change.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub locks: Vec<Lock>,
    pub files: Vec<FileRule>,
}

/// A command that checks generated code with the language's tools (formatting, static
/// analysis), run in a container by the conformance suite. Both fields may use `{{ versions.x }}`,
/// as may the image and command of a [`Lock`].
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Check {
    /// A Docker image with the toolchain.
    pub image: String,
    /// A shell command run in the output directory; it fails when the code is not clean.
    pub command: String,
}

/// How to regenerate lock files: a command run in a container in the output directory of an
/// application generated with the pack, whose results are copied back into the templates.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Lock {
    /// A Docker image with the package manager.
    pub image: String,
    /// A shell command that writes the lock files.
    pub command: String,
    pub files: Vec<LockFile>,
}

/// A file a [`Lock`] command writes, and the template it goes back to.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LockFile {
    /// Path in the output directory.
    pub output: String,
    /// Path under `templates/`. In a `.j2` template, the application's name becomes
    /// `{{ app.name | kebab }}` again.
    pub template: String,
    /// Copies only the part from the first line that starts with this text, in place of the
    /// template's part from its own first such line (the `require` blocks of a `go.mod`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Info {
    pub name: String,
    /// The pack this one extends.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extends: Option<String>,
    pub title: String,
    pub description: String,
    /// Incremented whenever the generated code changes for the same application.
    pub revision: u32,
    /// Version of the application model the templates read ([`codabra_ir::IR_VERSION`]).
    pub ir_version: u32,
    pub default_port: u16,
    /// Databases the pack supports; the first one is the default.
    pub databases: Vec<String>,
}

/// How the pack spells identifiers.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Naming {
    /// Words written in capitals by `pascal` and `camel` (Go writes `ID`, not `Id`).
    #[serde(default)]
    pub initialisms: Vec<String>,
    /// Keywords of the language: a local name that is one gets a trailing `_`.
    #[serde(default)]
    pub reserved: Vec<String>,
}

/// What the pack can render. Generation stops with the list of everything an application uses
/// beyond these, instead of producing code that fails at run time.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Capabilities {
    /// Scalar type names, plus `enum` and `list`.
    #[serde(default)]
    pub types: Vec<String>,
    /// `belongs_to`, `has_many`, `many_to_many`.
    #[serde(default)]
    pub relations: Vec<String>,
    /// Endpoint actions: `list`, `get`, `create`, `update`, `delete`, `run`, `redirect`,
    /// `account`.
    #[serde(default)]
    pub actions: Vec<String>,
    /// Account operations: `register`, `login`, `logout`, `me`.
    #[serde(default)]
    pub account: Vec<String>,
    /// Function steps.
    #[serde(default)]
    pub steps: Vec<String>,
    /// Expression operators, by name (see [`crate::context::op_name`]).
    #[serde(default)]
    pub operators: Vec<String>,
    #[serde(default)]
    pub builtins: Vec<String>,
    /// Validation rules.
    #[serde(default)]
    pub rules: Vec<String>,
    #[serde(default)]
    pub auth: bool,
    #[serde(default)]
    pub policies: bool,
    #[serde(default)]
    pub events: bool,
    /// Whether the pack renders views. A pack that does not (an API) ignores them: another
    /// target of the project renders them.
    #[serde(default)]
    pub views: bool,
}

/// Post-processing applied to every rendered file.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Output {
    /// Replaces runs of blank lines with one, so templates can space blocks freely.
    #[serde(default = "yes")]
    pub collapse_blank_lines: bool,
}

impl Default for Output {
    fn default() -> Self {
        Output { collapse_blank_lines: true }
    }
}

fn yes() -> bool {
    true
}

/// One file, or one file per item, written by the pack.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct FileRule {
    /// Path under `templates/`. A `.j2` file is rendered; any other file is copied as is.
    pub source: String,
    /// Output path, relative to the target's output directory. It is a template too: with
    /// `each`, `{{ model.name | snake }}.go`.
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub each: Option<Each>,
    /// A template expression: the file is written only when it is true (`app.auth`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<String>,
    #[serde(default)]
    pub owner: Owner,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Each {
    Models,
    Enums,
    Functions,
    Policies,
    Routes,
}

impl Each {
    /// The key of the item in the template context and of its list in `app`.
    pub fn names(self) -> (&'static str, &'static str) {
        match self {
            Each::Models => ("model", "models"),
            Each::Enums => ("enum", "enums"),
            Each::Functions => ("function", "functions"),
            Each::Policies => ("policy", "policies"),
            Each::Routes => ("route", "routes"),
        }
    }
}

/// Who owns a written file.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Owner {
    /// Rewritten on every generation, deleted when no longer produced.
    #[default]
    Codabra,
    /// Written once when missing, then left to the user: never overwritten nor deleted.
    User,
}

impl Pack {
    /// The pack named `name`: the project's own first, then the built-in one.
    pub fn find(root: &Path, name: &str) -> Result<Pack, EngineError> {
        let raw = Raw::load(root, name, false, 0)?;
        let mut manifest: Manifest = toml::Value::Table(raw.manifest)
            .try_into()
            .map_err(|error: toml::de::Error| EngineError::InvalidPack { pack: raw.label.clone(), message: error.to_string() })?;
        let versions = manifest.versions.clone();
        let expand = |text: &mut String| -> Result<(), EngineError> {
            *text = minijinja::Environment::new()
                .render_str(text, minijinja::context! { versions => minijinja::Value::from_pairs(versions.clone()) })
                .map_err(|error| EngineError::InvalidPack { pack: raw.label.clone(), message: error.to_string() })?;
            Ok(())
        };
        if let Some(check) = &mut manifest.check {
            expand(&mut check.image)?;
            expand(&mut check.command)?;
        }
        for lock in &mut manifest.locks {
            expand(&mut lock.image)?;
            expand(&mut lock.command)?;
        }
        for rule in &manifest.files {
            if !raw.templates.contains_key(&rule.source) {
                return Err(EngineError::InvalidPack {
                    pack: raw.label,
                    message: format!("files: `{}` is not in templates/", rule.source),
                });
            }
        }
        if let Some(message) = manifest.capabilities.unknown() {
            return Err(EngineError::InvalidPack { pack: raw.label, message });
        }
        if manifest.pack.databases.is_empty() {
            return Err(EngineError::InvalidPack { pack: raw.label, message: "pack.databases must name at least one database".into() });
        }
        Ok(Pack { manifest, templates: raw.templates, origin: raw.origin })
    }

    /// Names of the packs available to the project at `root`, sorted.
    pub fn names(root: &Path) -> Vec<String> {
        let mut names: Vec<String> = BUILTIN
            .dirs()
            .filter(|dir| dir.get_file(dir.path().join("target.toml")).is_some())
            .filter_map(|dir| dir.path().file_name().map(|name| name.to_string_lossy().into_owned()))
            .collect();
        if let Ok(entries) = fs::read_dir(root.join(LOCAL_PACKS)) {
            for entry in entries.flatten() {
                if entry.path().join("target.toml").is_file() {
                    names.push(entry.file_name().to_string_lossy().into_owned());
                }
            }
        }
        names.sort();
        names.dedup();
        names
    }

    pub fn name(&self) -> &str {
        &self.manifest.pack.name
    }
}

/// A pack as read, before its manifest is checked: `extends` already applied.
struct Raw {
    manifest: toml::Table,
    templates: BTreeMap<String, String>,
    origin: Origin,
    /// How errors name the pack.
    label: String,
}

impl Raw {
    /// Reads the pack `name` and the packs it extends. A pack that extends its own name (a
    /// project's pack refining the built-in one) reads the built-in one as its base.
    fn load(root: &Path, name: &str, builtin_only: bool, depth: usize) -> Result<Raw, EngineError> {
        if depth > MAX_EXTENDS {
            return Err(EngineError::InvalidPack {
                pack: name.into(),
                message: format!("pack.extends crosses more than {MAX_EXTENDS} packs, or loops"),
            });
        }
        let local = root.join(LOCAL_PACKS).join(name);
        let mut raw = if !builtin_only && local.join("target.toml").is_file() {
            Raw::from_dir(&local)?
        } else {
            match BUILTIN.get_dir(name) {
                Some(dir) => Raw::from_embedded(dir)?,
                None => return Err(EngineError::UnknownPack { name: name.into(), available: Pack::names(root) }),
            }
        };
        let base = raw.manifest.get("pack").and_then(|pack| pack.get("extends")).and_then(toml::Value::as_str).map(str::to_owned);
        if let Some(base) = base {
            let base = Raw::load(root, &base, base == name, depth + 1)?;
            raw.manifest = merge(base.manifest, raw.manifest);
            let mut templates = base.templates;
            templates.append(&mut raw.templates);
            raw.templates = templates;
        }
        Ok(raw)
    }

    fn from_embedded(dir: &Dir<'static>) -> Result<Raw, EngineError> {
        let label = dir.path().display().to_string();
        let manifest_path = dir.path().join("target.toml");
        let manifest = dir
            .get_file(&manifest_path)
            .and_then(|file| file.contents_utf8())
            .ok_or_else(|| EngineError::InvalidPack { pack: label.clone(), message: "target.toml is missing or not UTF-8".into() })?;
        let mut templates = BTreeMap::new();
        collect_embedded(dir, &dir.path().join("templates"), &mut templates, &label)?;
        Ok(Raw { manifest: parse(&label, manifest)?, templates, origin: Origin::Builtin, label })
    }

    fn from_dir(dir: &Path) -> Result<Raw, EngineError> {
        let label = dir.display().to_string();
        let manifest = fs::read_to_string(dir.join("target.toml")).map_err(|error| EngineError::io(dir.join("target.toml"), error))?;
        let mut templates = BTreeMap::new();
        let base = dir.join("templates");
        if base.is_dir() {
            collect_dir(&base, &base, &mut templates, &label)?;
        }
        Ok(Raw { manifest: parse(&label, &manifest)?, templates, origin: Origin::Local(dir.to_path_buf()), label })
    }
}

fn parse(label: &str, manifest: &str) -> Result<toml::Table, EngineError> {
    manifest.parse::<toml::Table>().map_err(|error| EngineError::InvalidPack { pack: label.into(), message: error.to_string() })
}

/// The manifest of a pack that extends `base`: tables merge key by key, anything else of
/// `derived` replaces the base's value.
fn merge(mut base: toml::Table, derived: toml::Table) -> toml::Table {
    for (key, value) in derived {
        match (base.remove(&key), value) {
            (Some(toml::Value::Table(base_table)), toml::Value::Table(table)) => {
                base.insert(key, toml::Value::Table(merge(base_table, table)));
            }
            (_, value) => {
                base.insert(key, value);
            }
        }
    }
    base
}

fn collect_embedded(dir: &Dir<'static>, base: &Path, out: &mut BTreeMap<String, String>, pack: &str) -> Result<(), EngineError> {
    for file in dir.files() {
        if let Ok(relative) = file.path().strip_prefix(base) {
            let text = file.contents_utf8().ok_or_else(|| EngineError::InvalidPack {
                pack: pack.into(),
                message: format!("templates/{} is not UTF-8", relative.display()),
            })?;
            out.insert(slashes(relative), text.to_owned());
        }
    }
    for sub in dir.dirs() {
        collect_embedded(sub, base, out, pack)?;
    }
    Ok(())
}

fn collect_dir(dir: &Path, base: &Path, out: &mut BTreeMap<String, String>, pack: &str) -> Result<(), EngineError> {
    let entries = fs::read_dir(dir).map_err(|error| EngineError::io(dir, error))?;
    for entry in entries {
        let path = entry.map_err(|error| EngineError::io(dir, error))?.path();
        if path.is_dir() {
            collect_dir(&path, base, out, pack)?;
        } else if let Ok(relative) = path.strip_prefix(base) {
            let text = fs::read_to_string(&path).map_err(|error| EngineError::InvalidPack {
                pack: pack.into(),
                message: format!("templates/{}: {error}", relative.display()),
            })?;
            out.insert(slashes(relative), text);
        }
    }
    Ok(())
}

fn slashes(path: &Path) -> String {
    path.components().map(|component| component.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/")
}
