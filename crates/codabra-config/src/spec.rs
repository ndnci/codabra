//! The file format: `codabra.yml` and the specification documents it includes.
//!
//! These types mirror the files as written. They check the shape (known keys, value types);
//! the compiler checks the meaning (names, types, expressions) and reports errors with the
//! document path of each value.

use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::values::{BoolOrList, OneOrMany, Scalar, present, string_or_struct, unique_keys};

/// The project format this version of Codabra reads.
pub const FORMAT_VERSION: u32 = 1;

/// Declares a struct holding the specification sections, preceded by its own fields.
macro_rules! with_sections {
    ($(#[$meta:meta])* pub struct $name:ident { $($(#[$field_meta:meta])* pub $field:ident : $field_ty:ty,)* }) => {
        $(#[$meta])*
        pub struct $name {
            $($(#[$field_meta])* pub $field: $field_ty,)*
            /// Named sets of string values, used as field types: `Role: [member, admin]`.
            #[serde(default, deserialize_with = "unique_keys", skip_serializing_if = "IndexMap::is_empty")]
            pub enums: IndexMap<String, Vec<String>>,
            /// Persisted entities, by PascalCase name.
            #[serde(default, deserialize_with = "unique_keys", skip_serializing_if = "IndexMap::is_empty")]
            pub models: IndexMap<String, ModelSpec>,
            /// Accounts and sessions. At most one document may declare it.
            #[serde(default, skip_serializing_if = "Option::is_none")]
            pub auth: Option<AuthSpec>,
            /// Application logic, by PascalCase name.
            #[serde(default, deserialize_with = "unique_keys", skip_serializing_if = "IndexMap::is_empty")]
            pub functions: IndexMap<String, FunctionSpec>,
            /// HTTP endpoints, keyed by `METHOD /path`.
            #[serde(default, deserialize_with = "unique_keys", skip_serializing_if = "IndexMap::is_empty")]
            pub endpoints: IndexMap<String, EndpointSpec>,
            /// CRUD endpoints for a model, keyed by the model name.
            #[serde(default, deserialize_with = "unique_keys", skip_serializing_if = "IndexMap::is_empty")]
            pub resources: IndexMap<String, Option<ResourceSpec>>,
            /// Authorization rules, by PascalCase name.
            #[serde(default, deserialize_with = "unique_keys", skip_serializing_if = "IndexMap::is_empty")]
            pub policies: IndexMap<String, PolicySpec>,
            /// Functions to call after a record is written, keyed by `Model.created`,
            /// `Model.updated` or `Model.deleted`.
            #[serde(default, deserialize_with = "unique_keys", skip_serializing_if = "IndexMap::is_empty")]
            pub events: IndexMap<String, OneOrMany>,
            /// Pages (experimental).
            #[serde(default, deserialize_with = "unique_keys", skip_serializing_if = "IndexMap::is_empty")]
            pub views: IndexMap<String, ViewSpec>,
        }

        impl $name {
            /// The specification sections of this file.
            pub fn sections(&self) -> Document {
                Document {
                    schema: None,
                    enums: self.enums.clone(),
                    models: self.models.clone(),
                    auth: self.auth.clone(),
                    functions: self.functions.clone(),
                    endpoints: self.endpoints.clone(),
                    resources: self.resources.clone(),
                    policies: self.policies.clone(),
                    events: self.events.clone(),
                    views: self.views.clone(),
                }
            }
        }
    };
}

with_sections! {
    /// `codabra.yml`: project settings, and optionally specification sections.
    #[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
    #[serde(deny_unknown_fields)]
    #[schemars(title = "Codabra project")]
    pub struct ProjectFile {
        /// Editor hint; ignored by Codabra.
        #[serde(rename = "$schema", default, skip_serializing_if = "Option::is_none")]
        pub schema: Option<String>,
        /// Format version of this project. Always 1.
        pub version: u32,
        /// Application name; defaults to the project directory name.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub name: Option<String>,
        /// Directories, relative to this file, whose `.yml`, `.yaml` and `.json` files are
        /// specification documents. Defaults to `[codabra]`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub include: Option<Vec<String>>,
        /// Built-in feature kits to add: `auth`, `admin`, `comments`.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub features: Vec<String>,
        /// Generated applications, by name. The name is the target unless `target` is given.
        #[serde(default, deserialize_with = "unique_keys", skip_serializing_if = "IndexMap::is_empty")]
        pub targets: IndexMap<String, Option<TargetSpec>>,
    }
}

with_sections! {
    /// A specification document: any file under an included directory.
    #[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
    #[serde(deny_unknown_fields)]
    #[schemars(title = "Codabra specification document")]
    pub struct Document {
        /// Editor hint; ignored by Codabra.
        #[serde(rename = "$schema", default, skip_serializing_if = "Option::is_none")]
        pub schema: Option<String>,
    }
}

impl Document {
    pub fn is_empty(&self) -> bool {
        self.enums.is_empty()
            && self.models.is_empty()
            && self.auth.is_none()
            && self.functions.is_empty()
            && self.endpoints.is_empty()
            && self.resources.is_empty()
            && self.policies.is_empty()
            && self.events.is_empty()
            && self.views.is_empty()
    }
}

/// One generated application.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TargetSpec {
    /// The target pack: a built-in one (`codabra targets` lists them) or one of the project's
    /// own, in `.codabra/targets/<name>/`. Defaults to the name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    /// Output directory, relative to the project. Defaults to `apps/<name>`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
    /// Defaults to `sqlite`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub database: Option<Database>,
    /// Port of the development server; defaults to the target's usual port.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    /// Settings specific to the target pack (for `nextjs`: `orm: drizzle | prisma`).
    #[serde(default, deserialize_with = "unique_keys", skip_serializing_if = "IndexMap::is_empty")]
    pub options: IndexMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Database {
    Sqlite,
    Postgresql,
    Mysql,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ModelSpec {
    /// Fields by camelCase name. `id` is implicit. A field is a type (`string`, `int?`,
    /// `User`, `Tag[]`) or a detailed definition.
    #[serde(deserialize_with = "unique_keys")]
    pub fields: IndexMap<String, FieldSpec>,
    /// Table name; defaults to the snake_case plural of the model name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub table: Option<String>,
    /// A field relating each record to the account that created it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    /// Adds `createdAt` and `updatedAt`, maintained by the server.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub timestamps: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// A type (`string`, `int?`, `User`, `Tag[]`) or a detailed definition.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(untagged)]
pub enum FieldSpec {
    Short(String),
    Full(FieldDetail),
}
string_or_struct!(FieldSpec, FieldDetail, "a type name or a field definition");

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FieldDetail {
    /// `string`, `text`, `int`, `float`, `bool`, `uuid`, `date`, `datetime`, `json`,
    /// `password`, an enum, a model, or a list of a model (`Tag[]`). A trailing `?` makes the
    /// field optional.
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    pub ty: Option<String>,
    /// Allowed values of an enum declared for this field only, instead of `type`.
    #[serde(rename = "enum", default, skip_serializing_if = "Option::is_none")]
    pub values: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub optional: Option<bool>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unique: bool,
    /// Value used when a client does not send one. `now` for `date` and `datetime` fields.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<Scalar>,
    /// Validation rules: `not_blank`, `email`, `url`, or `{ min_length: 3 }`, `{ max_length }`,
    /// `{ min }`, `{ max }`, `{ pattern }`, each with an optional `message`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<RuleSpec>,
    /// Returned by the API, but only set by the server.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub readonly: bool,
    /// Neither returned nor accepted by the API; only functions use it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub private: bool,
    /// For a list of a model: the field of that model pointing back here (a has-many
    /// relation). Without it, the relation is many-to-many.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// A rule name (`not_blank`, `email`, `url`) or a rule with a value.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(untagged)]
pub enum RuleSpec {
    Short(String),
    Full(RuleDetail),
}
string_or_struct!(RuleSpec, RuleDetail, "a rule name or a rule with a value");

/// Exactly one rule, with an optional message.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RuleDetail {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub not_blank: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_length: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_length: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    /// A regular expression the whole value must match.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern: Option<String>,
    /// Returned instead of the default message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AuthSpec {
    /// The account model.
    pub model: String,
    /// A unique string field used to sign in. Defaults to `email`.
    #[serde(default = "default_identifier")]
    pub identifier: String,
    /// A `password` field. Defaults to `password`.
    #[serde(default = "default_password")]
    pub password: String,
    /// Lifetime of a session. Defaults to 30.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_days: Option<u32>,
}

fn some_unique_keys<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Option<IndexMap<String, Scalar>>, D::Error> {
    unique_keys(deserializer).map(Some)
}

fn default_identifier() -> String {
    "email".into()
}

fn default_password() -> String {
    "password".into()
}

/// A type (`string`, `int?`) or a detailed parameter.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(untagged)]
pub enum ParamSpec {
    Short(String),
    Full(ParamDetail),
}
string_or_struct!(ParamSpec, ParamDetail, "a type name or a parameter definition");

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ParamDetail {
    #[serde(rename = "type")]
    pub ty: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub optional: Option<bool>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<RuleSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FunctionSpec {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, deserialize_with = "unique_keys", skip_serializing_if = "IndexMap::is_empty")]
    pub params: IndexMap<String, ParamSpec>,
    /// Type of the returned value. Without it, the function returns nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub returns: Option<String>,
    pub steps: Vec<StepSpec>,
}

/// One step: exactly one of `let`, `find`, `list`, `create`, `update`, `delete`, `if`, `call`,
/// `fail` or `return`, with the keys that step accepts. Values are expressions.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StepSpec {
    /// Binds names to values: `let: { total: price * quantity }`.
    #[serde(rename = "let", default, deserialize_with = "some_unique_keys", skip_serializing_if = "Option::is_none")]
    pub let_: Option<IndexMap<String, Scalar>>,
    /// The first record of this model matching `where`, or null; bound with `as`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub find: Option<String>,
    /// The records of this model matching `where`, with `order_by` and `limit`; bound with `as`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub list: Option<String>,
    /// Creates a record of this model from `data`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub create: Option<String>,
    /// Updates the record `id` of this model with `data`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub update: Option<String>,
    /// Deletes the record `id` of this model.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delete: Option<String>,
    /// Condition of `then` and `else`.
    #[serde(rename = "if", default, skip_serializing_if = "Option::is_none")]
    pub if_: Option<Scalar>,
    /// Calls a function with `args`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub call: Option<String>,
    /// Stops with an error: a message (status 400) or `{ status, code, message }`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fail: Option<FailSpec>,
    /// Returns a value, or nothing with `return: null`.
    #[serde(rename = "return", default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<Scalar>")]
    pub return_: Option<Option<Scalar>>,
    /// Equality filters: `where: { email: input }`.
    #[serde(rename = "where", default, deserialize_with = "some_unique_keys", skip_serializing_if = "Option::is_none")]
    pub where_: Option<IndexMap<String, Scalar>>,
    /// Record id of `update` and `delete`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<Scalar>,
    /// Field values of `create` and `update`.
    #[serde(default, deserialize_with = "some_unique_keys", skip_serializing_if = "Option::is_none")]
    pub data: Option<IndexMap<String, Scalar>>,
    /// Arguments of `call`.
    #[serde(default, deserialize_with = "some_unique_keys", skip_serializing_if = "Option::is_none")]
    pub args: Option<IndexMap<String, Scalar>>,
    /// Name bound to the result.
    #[serde(rename = "as", default, skip_serializing_if = "Option::is_none")]
    pub as_: Option<String>,
    /// Fields to sort a `list` by; a leading `-` sorts in descending order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order_by: Option<OneOrMany>,
    /// Maximum number of records of a `list`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<Scalar>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub then: Option<Vec<StepSpec>>,
    #[serde(rename = "else", default, skip_serializing_if = "Option::is_none")]
    pub else_: Option<Vec<StepSpec>>,
}

/// A message (status 400) or a detailed error.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(untagged)]
pub enum FailSpec {
    Short(String),
    Full(FailDetail),
}
string_or_struct!(FailSpec, FailDetail, "a message or an error definition");

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FailDetail {
    /// HTTP status, 400 to 599. Defaults to 400.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<u16>,
    /// snake_case code; derived from the status when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    pub message: String,
}

/// An action written as `<action> <argument>` (`list User`, `run Checkout`,
/// `redirect /login`, `account login`) or a detailed endpoint.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(untagged)]
pub enum EndpointSpec {
    Short(String),
    Full(Box<EndpointDetail>),
}
string_or_struct!(EndpointSpec, EndpointDetail, "an action such as `list User`, or an endpoint definition");

/// Exactly one action key, and options.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EndpointDetail {
    /// Lists the records of a model.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub list: Option<String>,
    /// Returns one record of a model.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub get: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub create: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub update: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delete: Option<String>,
    /// Calls a function with the request's parameters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    /// Redirects (302) to this location.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub redirect: Option<String>,
    /// `register`, `login`, `logout` or `me`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    /// Types of path parameters. Undeclared parameters are `uuid` when named `id` or ending
    /// in `Id`, `string` otherwise.
    #[serde(default, deserialize_with = "unique_keys", skip_serializing_if = "IndexMap::is_empty")]
    pub params: IndexMap<String, String>,
    /// Optional query parameters. On a `list`, a parameter named after a field filters by it.
    #[serde(default, deserialize_with = "unique_keys", skip_serializing_if = "IndexMap::is_empty")]
    pub query: IndexMap<String, ParamSpec>,
    /// Requires an authenticated account.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub auth: bool,
    /// Policy applied to a CRUD action.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub policy: Option<String>,
    /// Status of a successful `run`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// CRUD endpoints for one model.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ResourceSpec {
    /// Collection path; defaults to `/api/<kebab-case plural>`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// Actions to expose, among `list`, `get`, `create`, `update` and `delete`. Defaults to all.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub only: Option<Vec<String>>,
    /// `true` for every action, or the actions that require authentication.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth: Option<BoolOrList>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub policy: Option<String>,
    /// Fields the list endpoint can be filtered by, as query parameters.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub filters: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PolicySpec {
    pub model: String,
    pub rules: Vec<PolicyRuleSpec>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PolicyRuleSpec {
    /// `read`, `create`, `update`, `delete`, or a list of them.
    pub allow: OneOrMany,
    /// Condition, an expression over `user` and `resource`; `owner` is short for
    /// `resource.<owner field> == user.id`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<Scalar>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ViewSpec {
    /// URL path; defaults to `/<kebab-case name>`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub root: ComponentSpec,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ComponentSpec {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// `METHOD /path` of an endpoint.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub endpoint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<ComponentSpec>,
    #[serde(default, skip_serializing_if = "serde_json::Map::is_empty")]
    pub props: serde_json::Map<String, serde_json::Value>,
}
