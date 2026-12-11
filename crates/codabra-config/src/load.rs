//! Finding and reading a project.

// cspell:ignore modls

use std::fmt;
use std::path::{Component, Path, PathBuf};

use serde::de::DeserializeOwned;
use walkdir::WalkDir;

use crate::spec::{Document, FORMAT_VERSION, ProjectFile, TargetSpec};

/// Names of the project file, in order of preference.
pub const PROJECT_FILES: [&str; 2] = ["codabra.yml", "codabra.yaml"];
/// Directory of specification documents when `include` is not set.
pub const DEFAULT_INCLUDE: &str = "codabra";
/// Extensions of specification documents.
pub const DOCUMENT_EXTENSIONS: [&str; 3] = ["yml", "yaml", "json"];

/// A problem in a file, with its position when known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceError {
    /// Path relative to the project root.
    pub file: PathBuf,
    pub line: Option<usize>,
    pub column: Option<usize>,
    /// Location of the value in the document: `models.User.fields.email`.
    pub path: Option<String>,
    pub message: String,
}

impl fmt::Display for SourceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", crate::portable(&self.file))?;
        if let Some(line) = self.line {
            write!(f, ":{line}")?;
            if let Some(column) = self.column {
                write!(f, ":{column}")?;
            }
        }
        if let Some(path) = self.path.as_deref().filter(|path| !path.is_empty() && *path != ".") {
            write!(f, ": {path}")?;
        }
        write!(f, ": {}", self.message)
    }
}

impl std::error::Error for SourceError {}

#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    #[error("no codabra.yml in {} or its parent directories", .0.display())]
    NotFound(PathBuf),
    #[error("cannot read {}: {source}", path.display())]
    Io { path: PathBuf, source: std::io::Error },
    #[error("{} problem(s) in the project files", .0.len())]
    Invalid(Vec<SourceError>),
}

/// A document and the file it comes from.
#[derive(Debug, Clone, PartialEq)]
pub struct SourceDocument {
    /// Path relative to the project root.
    pub file: PathBuf,
    pub document: Document,
}

/// Project settings from `codabra.yml`.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub name: String,
    pub features: Vec<String>,
    pub targets: Vec<(String, TargetSpec)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Project {
    pub root: PathBuf,
    /// `codabra.yml` or `codabra.yaml`, relative to the root.
    pub file: PathBuf,
    pub settings: Settings,
    /// The project file's own sections first, then the included files in path order.
    pub documents: Vec<SourceDocument>,
}

/// The nearest directory, from `start` upwards, that contains a project file.
pub fn find_root(start: &Path) -> Option<PathBuf> {
    start.ancestors().find(|dir| project_file(dir).is_some()).map(Path::to_path_buf)
}

/// The project file of `dir`, if it has one.
pub fn project_file(dir: &Path) -> Option<PathBuf> {
    PROJECT_FILES.iter().map(|name| dir.join(name)).find(|path| path.is_file())
}

/// The files of the project whose `codabra.yml` is in `root`, relative to it: the project file,
/// then the specification files of the included directories in path order. Unlike [`load`] it
/// reads no specification file, so it lists them even when they have errors; an unreadable
/// `include` falls back to the default directory.
pub fn source_files(root: &Path) -> Vec<PathBuf> {
    let Some(file_path) = project_file(root) else {
        return Vec::new();
    };
    let include = std::fs::read_to_string(&file_path)
        .ok()
        .and_then(|text| serde_norway::from_str::<serde_norway::Value>(&text).ok())
        .and_then(|value| value.get("include").and_then(|include| include.as_sequence()).cloned())
        .map(|list| list.iter().filter_map(|item| item.as_str().map(str::to_owned)).collect::<Vec<_>>())
        .unwrap_or_else(|| vec![DEFAULT_INCLUDE.to_string()]);
    let mut files = vec![relative(root, &file_path)];
    for directory in include {
        let path = Path::new(&directory);
        if path.is_absolute() || path.components().any(|component| matches!(component, Component::ParentDir)) {
            continue;
        }
        let absolute = root.join(path);
        if absolute.is_dir()
            && let Ok(found) = document_files(&absolute)
        {
            files.extend(found.iter().map(|file| relative(root, file)).filter(|file| !files.contains(file)).collect::<Vec<_>>());
        }
    }
    files
}

/// Reads the project whose `codabra.yml` is in `root`. Every file is read, and every problem
/// is reported, before returning an error.
pub fn load(root: &Path) -> Result<Project, LoadError> {
    let file_path = project_file(root).ok_or_else(|| LoadError::NotFound(root.to_path_buf()))?;
    let file = relative(root, &file_path);
    let text = read(&file_path)?;
    let project_file: ProjectFile = parse(&file, &text).map_err(|error| LoadError::Invalid(vec![error]))?;

    let mut errors = Vec::new();
    if project_file.version != FORMAT_VERSION {
        errors.push(SourceError {
            file: file.clone(),
            line: None,
            column: None,
            path: Some("version".into()),
            message: format!(
                "this project uses format version {}, and this Codabra reads version {FORMAT_VERSION}: update Codabra",
                project_file.version
            ),
        });
    }

    let mut documents = vec![SourceDocument { file: file.clone(), document: project_file.sections() }];
    let include = project_file.include.clone();
    let directories = include.clone().unwrap_or_else(|| vec![DEFAULT_INCLUDE.to_string()]);
    for (index, directory) in directories.iter().enumerate() {
        let path = Path::new(directory);
        if path.is_absolute() || path.components().any(|component| matches!(component, Component::ParentDir)) {
            errors.push(SourceError {
                file: file.clone(),
                line: None,
                column: None,
                path: Some(format!("include[{index}]")),
                message: format!("`{directory}` must be a directory inside the project"),
            });
            continue;
        }
        let absolute = root.join(path);
        if !absolute.is_dir() {
            if include.is_some() {
                errors.push(SourceError {
                    file: file.clone(),
                    line: None,
                    column: None,
                    path: Some(format!("include[{index}]")),
                    message: format!("the directory `{directory}` does not exist"),
                });
            }
            continue;
        }
        for path in document_files(&absolute)? {
            let relative_path = relative(root, &path);
            let text = read(&path)?;
            match parse::<Document>(&relative_path, &text) {
                Ok(document) => documents.push(SourceDocument { file: relative_path, document }),
                Err(error) => errors.push(error),
            }
        }
    }

    if !errors.is_empty() {
        return Err(LoadError::Invalid(errors));
    }

    let name = project_file.name.clone().unwrap_or_else(|| {
        root.canonicalize()
            .ok()
            .and_then(|path| path.file_name().map(|name| name.to_string_lossy().into_owned()))
            .unwrap_or_else(|| "app".into())
    });
    let targets = project_file.targets.iter().map(|(name, spec)| (name.clone(), spec.clone().unwrap_or_default())).collect();
    Ok(Project { root: root.to_path_buf(), file, settings: Settings { name, features: project_file.features.clone(), targets }, documents })
}

/// Specification files under `dir`, sorted, skipping hidden entries.
fn document_files(dir: &Path) -> Result<Vec<PathBuf>, LoadError> {
    let mut files = Vec::new();
    let walker = WalkDir::new(dir)
        .follow_links(false)
        .sort_by_file_name()
        .into_iter()
        .filter_entry(|entry| entry.depth() == 0 || !entry.file_name().to_string_lossy().starts_with('.'));
    for entry in walker {
        let entry = entry.map_err(|error| LoadError::Io {
            path: error.path().unwrap_or(dir).to_path_buf(),
            source: error.into_io_error().unwrap_or_else(|| std::io::Error::other("cannot walk the directory")),
        })?;
        let is_document = entry
            .path()
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| DOCUMENT_EXTENSIONS.contains(&extension));
        if entry.file_type().is_file() && is_document {
            files.push(entry.into_path());
        }
    }
    Ok(files)
}

fn read(path: &Path) -> Result<String, LoadError> {
    std::fs::read_to_string(path).map_err(|source| LoadError::Io { path: path.to_path_buf(), source })
}

fn relative(root: &Path, path: &Path) -> PathBuf {
    path.strip_prefix(root).map(Path::to_path_buf).unwrap_or_else(|_| path.to_path_buf())
}

/// Parses YAML, or JSON when the file name ends in `.json`. A YAML file with only comments is
/// an empty document.
pub fn parse<T: DeserializeOwned + Default>(file: &Path, text: &str) -> Result<T, SourceError> {
    let is_json = file.extension().is_some_and(|extension| extension == "json");
    if is_json {
        let json_error = |error: &serde_json::Error, path: String| {
            let (line, column) = (error.line(), error.column());
            source_error(file, Some(line).filter(|line| *line > 0), Some(column).filter(|column| *column > 0), path, error.to_string())
        };
        let mut deserializer = serde_json::Deserializer::from_str(text);
        let value =
            serde_path_to_error::deserialize(&mut deserializer).map_err(|error| json_error(error.inner(), error.path().to_string()))?;
        deserializer.end().map_err(|error| json_error(&error, String::new()))?;
        return Ok(value);
    }

    let has_content = text.lines().any(|line| {
        let line = line.trim();
        !line.is_empty() && !line.starts_with('#') && line != "---" && line != "..."
    });
    if !has_content {
        return Ok(T::default());
    }
    let deserializer = serde_norway::Deserializer::from_str(text);
    serde_path_to_error::deserialize(deserializer).map_err(|error| {
        let location = error.inner().location();
        source_error(
            file,
            location.as_ref().map(|at| at.line()),
            location.as_ref().map(|at| at.column()),
            error.path().to_string(),
            error.inner().to_string(),
        )
    })
}

fn source_error(file: &Path, line: Option<usize>, column: Option<usize>, path: String, message: String) -> SourceError {
    SourceError { file: file.to_path_buf(), line, column, path: Some(path), message: strip_position(&message) }
}

/// serde_json and serde_norway append the position to their messages; it is reported apart.
fn strip_position(message: &str) -> String {
    let message = match message.find(" at line ") {
        Some(index) => &message[..index],
        None => message,
    };
    let message = match message.split_once(": ") {
        Some((head, tail))
            if head.contains(" at position ")
                || head.chars().all(|character| {
                    character.is_ascii_alphanumeric() || character == '.' || character == '[' || character == ']' || character == '_'
                }) =>
        {
            tail
        }
        _ => message,
    };
    message.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(dir: &Path, path: &str, text: &str) {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn loads_the_project_file_and_included_documents_in_order() {
        let dir = tempfile::tempdir().unwrap();
        write(
            dir.path(),
            "codabra.yml",
            "version: 1\nname: shop\ntargets:\n  go:\n  api:\n    target: node\nmodels:\n  User:\n    fields: { email: string }\n",
        );
        write(dir.path(), "codabra/b.yml", "models:\n  Order:\n    fields: { total: float }\n");
        write(dir.path(), "codabra/a/c.json", r#"{ "enums": { "Role": ["member"] } }"#);
        write(dir.path(), "codabra/.hidden/x.yml", "nonsense: true\n");
        write(dir.path(), "codabra/empty.yml", "# nothing yet\n");
        write(dir.path(), "codabra/notes.md", "ignored");

        let project = load(dir.path()).unwrap();
        assert_eq!(project.settings.name, "shop");
        assert_eq!(project.settings.targets.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(), ["go", "api"]);
        assert_eq!(project.settings.targets[1].1.target.as_deref(), Some("node"));
        let files: Vec<_> = project.documents.iter().map(|document| document.file.to_string_lossy().replace('\\', "/")).collect();
        assert_eq!(files, ["codabra.yml", "codabra/a/c.json", "codabra/b.yml", "codabra/empty.yml"]);
        assert!(project.documents[0].document.models.contains_key("User"));
        assert!(project.documents[3].document.is_empty());
    }

    #[test]
    fn lists_the_source_files_even_when_they_are_invalid() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "codabra.yml", "version: 1\nunknown: [\ninclude: [spec]\n");
        write(dir.path(), "codabra/a.yml", "modls: {}\n");
        write(dir.path(), "spec/b.yml", "models: {}\n");
        let files: Vec<_> = source_files(dir.path()).iter().map(|file| file.to_string_lossy().replace('\\', "/")).collect();
        assert_eq!(files, ["codabra.yml", "codabra/a.yml"], "an unreadable project file falls back to codabra/");

        write(dir.path(), "codabra.yml", "version: 1\ninclude: [spec, codabra]\n");
        let files: Vec<_> = source_files(dir.path()).iter().map(|file| file.to_string_lossy().replace('\\', "/")).collect();
        assert_eq!(files, ["codabra.yml", "spec/b.yml", "codabra/a.yml"]);
        assert!(source_files(&dir.path().join("spec")).is_empty());
    }

    #[test]
    fn reports_every_invalid_file_with_its_position() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "codabra.yml", "version: 1\n");
        write(dir.path(), "codabra/a.yml", "models:\n  User:\n    fields:\n      email: { type: string, uniq: true }\n");
        write(dir.path(), "codabra/b.json", "{ \"modls\": {} }");

        let LoadError::Invalid(errors) = load(dir.path()).unwrap_err() else { panic!("expected invalid files") };
        assert_eq!(errors.len(), 2);
        assert_eq!(errors[0].line, Some(4));
        assert_eq!(errors[0].path.as_deref(), Some("models.User.fields.email.uniq"));
        assert!(errors[0].message.starts_with("unknown field `uniq`"), "{}", errors[0].message);
        assert!(errors[1].message.starts_with("unknown field `modls`"), "{}", errors[1].message);
    }

    #[test]
    fn rejects_other_format_versions_and_escaping_includes() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "codabra.yml", "version: 2\ninclude: [../elsewhere, missing]\n");
        let LoadError::Invalid(errors) = load(dir.path()).unwrap_err() else { panic!("expected invalid files") };
        let messages: Vec<_> = errors.iter().map(|error| error.to_string()).collect();
        assert_eq!(messages.len(), 3, "{messages:?}");
        assert!(messages[0].contains("format version 2"));
        assert!(messages[1].contains("inside the project"));
        assert!(messages[2].contains("does not exist"));
    }

    #[test]
    fn finds_the_root_from_a_subdirectory() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "codabra.yaml", "version: 1\n");
        std::fs::create_dir_all(dir.path().join("apps/go")).unwrap();
        assert_eq!(find_root(&dir.path().join("apps/go")).as_deref(), Some(dir.path()));
    }
}
