//! Model events and views.

use codabra_config::ComponentSpec;
use codabra_ir::{Action, Component, ComponentKind, Endpoint, EventHandler, Method, ModelEvent, Type, View, naming};

use super::Compiler;
use crate::diagnostic::At;
use crate::suggest::did_you_mean;

const EVENTS: [&str; 3] = ["created", "updated", "deleted"];

impl Compiler<'_> {
    pub(super) fn compile_events(&mut self) {
        let collected = self.collected;
        for item in &collected.events {
            let at = At::new(&item.file, "events").key(&item.key);
            let Some((model, event)) = item.key.split_once('.') else {
                self.sink.error(&at, format!("events are keyed by `Model.event`, such as `User.created`, not `{}`", item.key));
                continue;
            };
            if !self.require_model(model, &at) {
                continue;
            }
            let Some(event) = ModelEvent::parse(event) else {
                let help = did_you_mean(event, EVENTS).or_else(|| Some(format!("events: {}", EVENTS.join(", "))));
                self.sink.error_help(&at, format!("unknown event `{event}`"), help);
                continue;
            };
            if item.functions.is_empty() {
                self.sink.error(&at, "name the function to call");
            }
            for (index, name) in item.functions.iter().enumerate() {
                let at = if item.functions.len() > 1 { at.index(index) } else { at.clone() };
                let Some(function) = self.functions.iter().find(|function| function.name == *name) else {
                    let help = did_you_mean(name, self.functions.iter().map(|function| function.name.as_str()));
                    self.sink.error_help(&at, format!("unknown function `{name}`"), help);
                    continue;
                };
                let takes_record =
                    matches!(function.params.as_slice(), [param] if param.ty == Type::Model(model.to_string()) && !param.optional);
                if !takes_record {
                    self.sink.error(&at, format!("{name} handles {model} events, so it takes one parameter of type {model}"));
                    continue;
                }
                let handler = EventHandler { model: model.to_string(), event, function: name.clone() };
                if self.events.contains(&handler) {
                    self.sink.warning(&at, format!("{name} is already called on {}", item.key));
                } else {
                    self.events.push(handler);
                }
            }
        }
    }

    pub(super) fn compile_views(&mut self) {
        let collected = self.collected;
        let mut paths: Vec<(String, String)> = Vec::new();
        for (name, item) in &collected.views {
            let at = At::new(&item.file, "views").key(name);
            if !self.check_type_name(name, "view", &at) {
                continue;
            }
            let spec = &item.value;
            let path = spec.path.clone().unwrap_or_else(|| format!("/{}", naming::kebab_case(name)));
            let Some(parsed) = self.parse_path(&path, &at.key("path")) else { continue };
            let path = parsed.to_string();
            if let Some((other, _)) = paths.iter().find(|(_, other_path)| *other_path == path) {
                self.sink.error(&at.key("path"), format!("the view {other} already uses `{path}`"));
                continue;
            }
            paths.push((name.clone(), path.clone()));
            let Some(root) = self.component(&spec.root, None, &at.key("root")) else { continue };
            self.views.push(View { name: name.clone(), path, title: spec.title.clone(), root });
        }
    }

    /// A component and its children. `form` is the enclosing form: `Some(None)` when that form
    /// has no valid endpoint, already reported, so its inputs are not reported again.
    fn component(&mut self, spec: &ComponentSpec, form: Option<Option<&Endpoint>>, at: &At) -> Option<Component> {
        let Some(kind) = ComponentKind::parse(&spec.kind) else {
            let names: Vec<&str> = ComponentKind::ALL.iter().map(|kind| kind.name()).collect();
            let help = did_you_mean(&spec.kind, names.iter().copied()).or_else(|| Some(format!("types: {}", names.join(", "))));
            self.sink.error_help(&at.key("type"), format!("unknown component type `{}`", spec.kind), help);
            return None;
        };
        let leaf = matches!(
            kind,
            ComponentKind::Heading
                | ComponentKind::Text
                | ComponentKind::Input
                | ComponentKind::Email
                | ComponentKind::Password
                | ComponentKind::Select
                | ComponentKind::Button
        );
        if leaf && !spec.children.is_empty() {
            self.sink.error(&at.key("children"), format!("{} {} has no children", article(kind.name()), kind.name()));
        }

        if let Some(model) = &spec.model {
            if !kind.shows_records() {
                self.sink.error(&at.key("model"), format!("`model` applies to card, list and table, not {}", kind.name()));
            } else {
                self.require_model(model, &at.key("model"));
            }
        }

        let endpoint = match &spec.endpoint {
            Some(key) => {
                let found = self.endpoints.iter().find(|endpoint| endpoint.key() == normalize_key(key)).cloned();
                match found {
                    Some(endpoint) => Some(endpoint),
                    None => {
                        let keys: Vec<String> = self.endpoints.iter().map(Endpoint::key).collect();
                        let help = did_you_mean(key, keys.iter().map(String::as_str));
                        self.sink.error_help(&at.key("endpoint"), format!("unknown endpoint `{key}`"), help);
                        None
                    }
                }
            }
            None => None,
        };
        if let Some(endpoint) = &endpoint {
            match kind {
                ComponentKind::Form if endpoint.method == Method::Get => {
                    self.sink.error(&at.key("endpoint"), "a form submits data: use a POST, PUT, PATCH or DELETE endpoint");
                }
                kind if kind.shows_records() => match (&endpoint.action, &spec.model) {
                    (Action::List { model, .. } | Action::Get { model, .. }, Some(declared)) if model != declared => {
                        self.sink.error(&at.key("endpoint"), format!("`{}` returns {model} records, not {declared}", endpoint.key()));
                    }
                    (Action::List { .. } | Action::Get { .. }, _) => {}
                    _ => self.sink.error(
                        &at.key("endpoint"),
                        format!("{} {} loads records: use a list or get endpoint", article(kind.name()), kind.name()),
                    ),
                },
                ComponentKind::Form | ComponentKind::Button => {}
                _ => self
                    .sink
                    .error(&at.key("endpoint"), format!("`endpoint` applies to form, card, list, table and button, not {}", kind.name())),
            }
        } else if kind == ComponentKind::Form && spec.endpoint.is_none() {
            self.sink.error(at, "a form needs the `endpoint` it submits to");
        }

        let input = matches!(kind, ComponentKind::Input | ComponentKind::Email | ComponentKind::Password | ComponentKind::Select);
        match (&spec.field, input) {
            (Some(field), true) => match form {
                Some(Some(form)) if !form.body.iter().any(|param| param.name == *field) => {
                    let help = did_you_mean(field, form.body.iter().map(|param| param.name.as_str()));
                    self.sink.error_help(&at.key("field"), format!("`{}` does not accept a field `{field}`", form.key()), help);
                }
                Some(_) => {}
                None => self.sink.error(at, format!("{} {} belongs inside a form", article(kind.name()), kind.name())),
            },
            (None, true) => self.sink.error(at, format!("{} {} needs the `field` it edits", article(kind.name()), kind.name())),
            (Some(_), false) => self.sink.error(&at.key("field"), format!("`field` applies to inputs, not {}", kind.name())),
            (None, false) => {}
        }

        let child_form = if kind == ComponentKind::Form { Some(endpoint.as_ref()) } else { form };
        let children: Vec<Component> = spec
            .children
            .iter()
            .enumerate()
            .filter_map(|(index, child)| self.component(child, child_form, &at.key("children").index(index)))
            .collect();
        Some(Component {
            kind,
            id: spec.id.clone(),
            label: spec.label.clone(),
            model: spec.model.clone(),
            endpoint: endpoint.map(|endpoint| endpoint.key()),
            field: spec.field.clone(),
            children,
            props: spec.props.clone(),
        })
    }
}

/// The indefinite article of a component type: "an email", "a form".
fn article(word: &str) -> &'static str {
    if word.starts_with(['a', 'e', 'i', 'o', 'u']) { "an" } else { "a" }
}

/// `get  /api/users` as `GET /api/users`.
fn normalize_key(key: &str) -> String {
    let mut words = key.split_whitespace();
    let method = words.next().unwrap_or_default().to_ascii_uppercase();
    let path = words.next().unwrap_or_default();
    format!("{method} {path}")
}
