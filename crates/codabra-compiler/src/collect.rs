//! Gathers the definitions of every document into one table, remembering where each one comes
//! from, and adds the feature kits.

use std::path::{Path, PathBuf};

use codabra_config::{AuthSpec, Document, EndpointSpec, FieldSpec, FunctionSpec, ModelSpec, PolicySpec, ResourceSpec, ViewSpec};
use indexmap::IndexMap;

use crate::diagnostic::{At, Sink};
use crate::features;
use crate::suggest::did_you_mean;

#[derive(Debug, Clone)]
pub(crate) struct Item<T> {
    pub file: PathBuf,
    pub value: T,
}

#[derive(Debug, Clone)]
pub(crate) struct ModelItem {
    pub file: PathBuf,
    pub spec: ModelSpec,
    /// The file of each field: a kit adds fields to a model defined elsewhere.
    pub field_files: IndexMap<String, PathBuf>,
}

#[derive(Debug, Clone)]
pub(crate) struct EventItem {
    pub file: PathBuf,
    pub key: String,
    pub functions: Vec<String>,
}

#[derive(Debug, Default)]
pub(crate) struct Collected {
    pub features: Vec<String>,
    pub enums: IndexMap<String, Item<Vec<String>>>,
    pub models: IndexMap<String, ModelItem>,
    pub auth: Option<Item<AuthSpec>>,
    pub functions: IndexMap<String, Item<FunctionSpec>>,
    pub endpoints: IndexMap<String, Item<EndpointSpec>>,
    pub resources: IndexMap<String, Item<ResourceSpec>>,
    pub policies: IndexMap<String, Item<PolicySpec>>,
    pub events: Vec<EventItem>,
    pub views: IndexMap<String, Item<ViewSpec>>,
}

/// Whether a later definition of an existing name is an error (project documents) or is
/// ignored (kits, which the project overrides).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Origin {
    Project,
    Kit,
}

pub(crate) fn collect(documents: &[(PathBuf, Document)], selected_features: &[String], project_file: &Path, sink: &mut Sink) -> Collected {
    let mut collected = Collected::default();
    for (file, document) in documents {
        add_document(&mut collected, file, document, Origin::Project, sink);
    }

    for (index, name) in selected_features.iter().enumerate() {
        if !features::names().any(|known| known == name) {
            sink.error_help(
                &At::new(project_file, "features").index(index),
                format!("unknown feature `{name}`"),
                did_you_mean(name, features::names())
                    .or_else(|| Some(format!("available: {}", features::names().collect::<Vec<_>>().join(", ")))),
            );
        }
    }
    for name in features::resolve(selected_features) {
        if let Some((file, document)) = features::document(name) {
            add_document(&mut collected, &file, &document, Origin::Kit, sink);
            collected.features.push(name.to_string());
        }
    }
    collected
}

fn add_document(collected: &mut Collected, file: &Path, document: &Document, origin: Origin, sink: &mut Sink) {
    let at = |section: &str, key: &str| At::new(file, section).key(key);

    for (name, values) in &document.enums {
        insert(&mut collected.enums, name, file, values.clone(), origin, &at("enums", name), sink);
    }

    for (name, spec) in &document.models {
        match collected.models.get_mut(name) {
            None => {
                let field_files = spec.fields.keys().map(|field| (field.clone(), file.to_path_buf())).collect();
                collected.models.insert(name.clone(), ModelItem { file: file.to_path_buf(), spec: spec.clone(), field_files });
            }
            Some(existing) if origin == Origin::Kit => {
                for (field, definition) in &spec.fields {
                    if !existing.spec.fields.contains_key(field) {
                        existing.spec.fields.insert(field.clone(), definition.clone());
                        existing.field_files.insert(field.clone(), file.to_path_buf());
                    }
                }
                if existing.spec.owner.is_none()
                    && spec.owner.is_some()
                    && existing.spec.fields.contains_key(spec.owner.as_deref().unwrap_or_default())
                {
                    existing.spec.owner.clone_from(&spec.owner);
                }
            }
            Some(existing) => {
                sink.error(
                    &at("models", name),
                    format!("the model `{name}` is already defined in {}", codabra_config::portable(&existing.file)),
                );
            }
        }
    }

    if let Some(auth) = &document.auth {
        match &collected.auth {
            None => collected.auth = Some(Item { file: file.to_path_buf(), value: auth.clone() }),
            Some(_) if origin == Origin::Kit => {}
            Some(existing) => {
                sink.error(&At::new(file, "auth"), format!("`auth` is already defined in {}", codabra_config::portable(&existing.file)))
            }
        }
    }

    for (name, spec) in &document.functions {
        insert(&mut collected.functions, name, file, spec.clone(), origin, &at("functions", name), sink);
    }
    for (key, spec) in &document.endpoints {
        insert(&mut collected.endpoints, key, file, spec.clone(), origin, &at("endpoints", key), sink);
    }
    for (model, spec) in &document.resources {
        insert(&mut collected.resources, model, file, spec.clone().unwrap_or_default(), origin, &at("resources", model), sink);
    }
    for (name, spec) in &document.policies {
        insert(&mut collected.policies, name, file, spec.clone(), origin, &at("policies", name), sink);
    }
    for (key, functions) in &document.events {
        collected.events.push(EventItem { file: file.to_path_buf(), key: key.clone(), functions: functions.to_vec() });
    }
    for (name, spec) in &document.views {
        insert(&mut collected.views, name, file, spec.clone(), origin, &at("views", name), sink);
    }
}

fn insert<T>(map: &mut IndexMap<String, Item<T>>, key: &str, file: &Path, value: T, origin: Origin, at: &At, sink: &mut Sink) {
    match map.get(key) {
        None => {
            map.insert(key.to_string(), Item { file: file.to_path_buf(), value });
        }
        Some(_) if origin == Origin::Kit => {}
        Some(existing) => {
            let section = at.path.split('.').next().unwrap_or_default();
            sink.error(at, format!("`{key}` is already defined in {} ({section})", codabra_config::portable(&existing.file)));
        }
    }
}

/// The short form of a field (`string`, `User?`) as a detailed definition.
pub(crate) fn field_detail(spec: &FieldSpec) -> codabra_config::FieldDetail {
    match spec {
        FieldSpec::Short(ty) => codabra_config::FieldDetail { ty: Some(ty.clone()), ..Default::default() },
        FieldSpec::Full(detail) => detail.clone(),
    }
}
