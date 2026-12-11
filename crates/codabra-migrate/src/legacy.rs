//! The format of Codabra 0.2: `codabra.json` and the JSON files of `config/models`,
//! `config/routes`, `config/views`, `config/functions`, `config/events` and `config/voters`.
//!
//! Reading is lenient, like the old loader: unknown keys are ignored, and a file holds one
//! definition or a list of them.

use std::fs;
use std::path::{Path, PathBuf};

use indexmap::IndexMap;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use walkdir::WalkDir;

use crate::Error;

pub const PROJECT_FILE: &str = "codabra.json";
pub const CONFIG_DIR: &str = "config";
pub const SECTIONS: [&str; 6] = ["models", "routes", "views", "functions", "events", "voters"];
/// JSON schemas the old CLI copied into each project.
pub const SCHEMAS_DIR: &str = ".codabra/schemas";

#[derive(Debug, Default, Deserialize)]
pub struct ProjectJson {
    #[serde(default)]
    pub providers: Vec<Provider>,
    #[serde(default)]
    pub features: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct Provider {
    pub provider: String,
    pub orm: Option<String>,
    pub database: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ModelDef {
    pub name: String,
    #[serde(default)]
    pub fields: IndexMap<String, FieldDef>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum FieldDef {
    Short(String),
    Full(FieldDetail),
}

#[derive(Debug, Clone, Deserialize)]
pub struct FieldDetail {
    #[serde(rename = "type")]
    pub ty: String,
    pub required: Option<bool>,
    pub default: Option<Value>,
    #[serde(default)]
    pub unique: bool,
    pub relation: Option<RelationDef>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RelationDef {
    pub model: String,
    #[serde(rename = "type")]
    pub kind: String,
}

impl FieldDef {
    pub fn detail(&self) -> FieldDetail {
        match self {
            FieldDef::Short(ty) => FieldDetail { ty: ty.clone(), required: None, default: None, unique: false, relation: None },
            FieldDef::Full(detail) => detail.clone(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct RouteDef {
    pub method: String,
    pub path: String,
    #[serde(default)]
    pub body: IndexMap<String, ParamDef>,
    pub response: Option<String>,
    pub redirect: Option<String>,
    pub function: Option<String>,
    #[serde(default)]
    pub auth: bool,
    pub voter: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum ParamDef {
    Short(String),
    Full(ParamDetail),
}

#[derive(Debug, Clone, Deserialize)]
pub struct ParamDetail {
    #[serde(rename = "type")]
    pub ty: String,
    pub required: Option<bool>,
    #[serde(default)]
    pub validation: Vec<Validation>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum Validation {
    Name(String),
    Rule { rule: String, value: Option<Value>, message: Option<String> },
}

impl ParamDef {
    pub fn ty(&self) -> &str {
        match self {
            ParamDef::Short(ty) => ty,
            ParamDef::Full(detail) => &detail.ty,
        }
    }

    pub fn required(&self) -> bool {
        match self {
            ParamDef::Short(_) => true,
            ParamDef::Full(detail) => detail.required != Some(false),
        }
    }

    pub fn validation(&self) -> &[Validation] {
        match self {
            ParamDef::Short(_) => &[],
            ParamDef::Full(detail) => &detail.validation,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct ViewDef {
    pub name: String,
    pub path: Option<String>,
    pub root: Component,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Component {
    #[serde(rename = "type")]
    pub kind: String,
    pub id: Option<String>,
    pub label: Option<String>,
    pub model: Option<String>,
    pub route: Option<String>,
    #[serde(default)]
    pub fields: Vec<Component>,
    #[serde(default)]
    pub children: Vec<Component>,
    #[serde(default)]
    pub props: serde_json::Map<String, Value>,
}

#[derive(Debug, Deserialize)]
pub struct FunctionDef {
    pub name: String,
    #[serde(default)]
    pub params: IndexMap<String, ParamDef>,
    #[serde(default)]
    pub steps: Vec<StepDef>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct StepDef {
    #[serde(rename = "type")]
    pub kind: String,
    pub model: Option<String>,
    pub data: Option<IndexMap<String, Value>>,
    #[serde(rename = "where")]
    pub filter: Option<IndexMap<String, Value>>,
    pub condition: Option<String>,
    #[serde(default)]
    pub then: Vec<StepDef>,
    #[serde(rename = "else", default)]
    pub otherwise: Vec<StepDef>,
    pub function: Option<String>,
    pub value: Option<Value>,
}

#[derive(Debug, Deserialize)]
pub struct EventDef {
    pub name: Option<String>,
    pub trigger: String,
    pub function: String,
}

#[derive(Debug, Deserialize)]
pub struct VoterDef {
    pub name: String,
    #[serde(default)]
    pub rules: Vec<VoterRule>,
}

#[derive(Debug, Deserialize)]
pub struct VoterRule {
    #[serde(default)]
    pub methods: Vec<String>,
    pub resource: String,
    pub condition: Option<VoterCondition>,
}

#[derive(Debug, Deserialize)]
pub struct VoterCondition {
    pub field: Option<String>,
    pub operator: Option<String>,
    pub value: Option<Value>,
    #[serde(rename = "self", default)]
    pub own: bool,
}

/// Definitions with the file they come from.
#[derive(Debug)]
pub struct Sourced<T> {
    pub file: PathBuf,
    pub value: T,
}

/// A whole project in the old format.
#[derive(Debug, Default)]
pub struct LegacyProject {
    pub settings: ProjectJson,
    pub models: Vec<Sourced<ModelDef>>,
    pub routes: Vec<Sourced<RouteDef>>,
    pub views: Vec<Sourced<ViewDef>>,
    pub functions: Vec<Sourced<FunctionDef>>,
    pub events: Vec<Sourced<EventDef>>,
    pub voters: Vec<Sourced<VoterDef>>,
    /// Every file read, relative to the root: they are removed once the project is migrated.
    pub files: Vec<PathBuf>,
}

/// Whether `dir` holds a project in the old format: a `codabra.json`, or a `config/` directory
/// whose JSON files reference the old Codabra schemas.
pub fn is_legacy(dir: &Path) -> bool {
    if dir.join(PROJECT_FILE).is_file() {
        return true;
    }
    let config = dir.join(CONFIG_DIR);
    if !config.is_dir() {
        return false;
    }
    SECTIONS.iter().any(|section| {
        json_files(&config.join(section)).iter().any(|file| fs::read_to_string(file).is_ok_and(|text| text.contains(".codabra/schemas/")))
    })
}

pub fn read(root: &Path) -> Result<LegacyProject, Error> {
    let mut project = LegacyProject::default();
    let project_file = root.join(PROJECT_FILE);
    if project_file.is_file() {
        project.settings = parse(root, &project_file)?;
        project.files.push(PathBuf::from(PROJECT_FILE));
    }
    let config = root.join(CONFIG_DIR);
    for section in SECTIONS {
        for path in json_files(&config.join(section)) {
            let relative = path.strip_prefix(root).unwrap_or(&path).to_path_buf();
            let value: Value = parse(root, &path)?;
            match section {
                "models" => push(&mut project.models, &relative, value)?,
                "routes" => {
                    let routes = match value {
                        Value::Object(mut map) if map.get("routes").is_some_and(Value::is_array) => {
                            map.remove("routes").unwrap_or_default()
                        }
                        other => other,
                    };
                    push(&mut project.routes, &relative, routes)?;
                }
                "views" => push(&mut project.views, &relative, value)?,
                "functions" => push(&mut project.functions, &relative, value)?,
                "events" => push(&mut project.events, &relative, value)?,
                _ => push(&mut project.voters, &relative, value)?,
            }
            project.files.push(relative);
        }
    }
    Ok(project)
}

/// Adds one definition, or each definition of a list.
fn push<T: DeserializeOwned>(target: &mut Vec<Sourced<T>>, file: &Path, value: Value) -> Result<(), Error> {
    let items = match value {
        Value::Array(items) => items,
        other => vec![other],
    };
    for item in items {
        let value =
            serde_json::from_value(item).map_err(|error| Error::Invalid { file: file.to_path_buf(), message: error.to_string() })?;
        target.push(Sourced { file: file.to_path_buf(), value });
    }
    Ok(())
}

fn parse<T: DeserializeOwned>(root: &Path, path: &Path) -> Result<T, Error> {
    let text = fs::read_to_string(path).map_err(|source| Error::Io { path: path.to_path_buf(), source })?;
    serde_json::from_str(&text)
        .map_err(|error| Error::Invalid { file: path.strip_prefix(root).unwrap_or(path).to_path_buf(), message: error.to_string() })
}

/// The JSON files below `dir`, in path order, like the old loader.
fn json_files(dir: &Path) -> Vec<PathBuf> {
    if !dir.is_dir() {
        return Vec::new();
    }
    WalkDir::new(dir)
        .sort_by_file_name()
        .into_iter()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_file() && entry.path().extension().is_some_and(|extension| extension == "json"))
        .map(|entry| entry.into_path())
        .collect()
}
