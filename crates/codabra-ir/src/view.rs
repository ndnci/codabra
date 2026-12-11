//! Declarative pages (experimental: the component set will grow).

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct View {
    pub name: String,
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub root: Component,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Component {
    pub kind: ComponentKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// The model a table, list or card displays.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// The endpoint a form submits to or a collection loads from, as `METHOD /path`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub endpoint: Option<String>,
    /// The model field an input is bound to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<Component>,
    #[serde(skip_serializing_if = "serde_json::Map::is_empty")]
    pub props: serde_json::Map<String, serde_json::Value>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ComponentKind {
    Container,
    Flex,
    Heading,
    Text,
    Card,
    List,
    Table,
    Form,
    Input,
    Email,
    Password,
    Select,
    Button,
}

impl ComponentKind {
    pub const ALL: [ComponentKind; 13] = [
        ComponentKind::Container,
        ComponentKind::Flex,
        ComponentKind::Heading,
        ComponentKind::Text,
        ComponentKind::Card,
        ComponentKind::List,
        ComponentKind::Table,
        ComponentKind::Form,
        ComponentKind::Input,
        ComponentKind::Email,
        ComponentKind::Password,
        ComponentKind::Select,
        ComponentKind::Button,
    ];

    pub fn name(self) -> &'static str {
        match self {
            ComponentKind::Container => "container",
            ComponentKind::Flex => "flex",
            ComponentKind::Heading => "heading",
            ComponentKind::Text => "text",
            ComponentKind::Card => "card",
            ComponentKind::List => "list",
            ComponentKind::Table => "table",
            ComponentKind::Form => "form",
            ComponentKind::Input => "input",
            ComponentKind::Email => "email",
            ComponentKind::Password => "password",
            ComponentKind::Select => "select",
            ComponentKind::Button => "button",
        }
    }

    pub fn parse(text: &str) -> Option<ComponentKind> {
        ComponentKind::ALL.into_iter().find(|kind| kind.name() == text)
    }

    /// Components that display the records of a model.
    pub fn shows_records(self) -> bool {
        matches!(self, ComponentKind::Card | ComponentKind::List | ComponentKind::Table)
    }
}
