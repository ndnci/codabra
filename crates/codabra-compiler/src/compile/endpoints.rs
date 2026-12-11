//! HTTP endpoints, written one by one or generated from `resources`.

use codabra_config::{BoolOrList, EndpointDetail, EndpointSpec, ParamSpec};
use codabra_ir::{AccountAction, Action, Assignment, Endpoint, Expr, Method, Model, Param, Path, Segment, Type, naming};
use indexmap::IndexMap;

use super::Compiler;
use super::functions::param_type;
use crate::diagnostic::At;
use crate::suggest::did_you_mean;

const ACTIONS: [&str; 8] = ["list", "get", "create", "update", "delete", "run", "redirect", "account"];
const CRUD: [&str; 5] = ["list", "get", "create", "update", "delete"];
const ACCOUNT: [&str; 4] = ["register", "login", "logout", "me"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Crud {
    List,
    Get,
    Create,
    Update,
    Delete,
}

impl Crud {
    fn parse(text: &str) -> Option<Crud> {
        Some(match text {
            "list" => Crud::List,
            "get" => Crud::Get,
            "create" => Crud::Create,
            "update" => Crud::Update,
            "delete" => Crud::Delete,
            _ => return None,
        })
    }

    fn name(self) -> &'static str {
        match self {
            Crud::List => "list",
            Crud::Get => "get",
            Crud::Create => "create",
            Crud::Update => "update",
            Crud::Delete => "delete",
        }
    }

    /// The method of the generated endpoint, and the methods an endpoint may use.
    fn methods(self) -> &'static [Method] {
        match self {
            Crud::List | Crud::Get => &[Method::Get],
            Crud::Create => &[Method::Post],
            Crud::Update => &[Method::Patch, Method::Put],
            Crud::Delete => &[Method::Delete],
        }
    }
}

/// A CRUD endpoint to build.
struct CrudRequest<'a> {
    verb: Crud,
    model: &'a str,
    method: Method,
    path: Path,
    query: Vec<Param>,
    auth: bool,
    policy: Option<&'a str>,
    description: Option<String>,
}

impl Compiler<'_> {
    pub(super) fn compile_endpoints(&mut self) {
        let collected = self.collected;
        for (key, item) in &collected.endpoints {
            let at = At::new(&item.file, "endpoints").key(key);
            let detail = match &item.value {
                EndpointSpec::Short(text) => match self.short_endpoint(text, &at) {
                    Some(detail) => detail,
                    None => continue,
                },
                EndpointSpec::Full(detail) => (**detail).clone(),
            };
            let Some((method, path)) = self.endpoint_key(key, &at) else { continue };
            if let Some(endpoint) = self.endpoint(method, path, &detail, &at) {
                self.add_endpoint(endpoint, at);
            }
        }
        for (model, item) in &collected.resources {
            let at = At::new(&item.file, "resources").key(model);
            for (endpoint, at) in self.resource(model, &item.value, &at) {
                self.add_endpoint(endpoint, at);
            }
        }
    }

    fn add_endpoint(&mut self, endpoint: Endpoint, at: At) {
        let clash = self.endpoints.iter().position(|other| other.method == endpoint.method && other.path.shape() == endpoint.path.shape());
        if let Some(index) = clash {
            let other = &self.endpoints[index];
            let origin = &self.endpoint_origins[index];
            let place = format!("{}: {}", codabra_config::portable(&origin.file), origin.path);
            let message = if other.key() == endpoint.key() {
                format!("`{}` is already defined ({place})", endpoint.key())
            } else {
                format!("`{}` matches the same requests as `{}` ({place})", endpoint.key(), other.key())
            };
            self.sink.error(&at, message);
            return;
        }
        self.endpoints.push(endpoint);
        self.endpoint_origins.push(at);
    }

    /// `list User` as a detailed endpoint.
    fn short_endpoint(&mut self, text: &str, at: &At) -> Option<EndpointDetail> {
        let words: Vec<&str> = text.split_whitespace().collect();
        let [action, argument] = words.as_slice() else {
            self.sink.error(at, format!("write `<action> <argument>`, such as `list User` or `run Checkout`, not `{text}`"));
            return None;
        };
        let argument = Some((*argument).to_string());
        let mut detail = EndpointDetail::default();
        match *action {
            "list" => detail.list = argument,
            "get" => detail.get = argument,
            "create" => detail.create = argument,
            "update" => detail.update = argument,
            "delete" => detail.delete = argument,
            "run" => detail.run = argument,
            "redirect" => detail.redirect = argument,
            "account" => detail.account = argument,
            other => {
                let help = did_you_mean(other, ACTIONS).or_else(|| Some(format!("actions: {}", ACTIONS.join(", "))));
                self.sink.error_help(at, format!("unknown action `{other}`"), help);
                return None;
            }
        }
        Some(detail)
    }

    /// `GET /api/users/:id`.
    fn endpoint_key(&mut self, key: &str, at: &At) -> Option<(Method, Path)> {
        let Some((method, path)) = key.trim().split_once(' ') else {
            self.sink.error(at, format!("endpoints are keyed by `METHOD /path`, such as `GET /api/users`, not `{key}`"));
            return None;
        };
        let Some(parsed) = Method::parse(method) else {
            let help = match Method::parse(&method.to_ascii_uppercase()) {
                Some(upper) => Some(format!("write `{upper}`")),
                None => Some("methods: GET, POST, PUT, PATCH, DELETE".into()),
            };
            self.sink.error_help(at, format!("unknown method `{method}`"), help);
            return None;
        };
        Some((parsed, self.parse_path(path.trim(), at)?))
    }

    pub(super) fn parse_path(&mut self, text: &str, at: &At) -> Option<Path> {
        if !text.starts_with('/') {
            self.sink.error(at, format!("a path starts with `/`: `{text}`"));
            return None;
        }
        if text == "/" {
            return Some(Path { segments: Vec::new() });
        }
        if text.ends_with('/') {
            self.sink.error(at, format!("remove the `/` at the end of `{text}`"));
            return None;
        }
        let mut segments = Vec::new();
        for segment in text[1..].split('/') {
            if let Some(name) = segment.strip_prefix(':') {
                if !naming::is_camel_case(name) {
                    self.sink.error(at, format!("path parameters are camelCase, such as `:id` or `:postId`: `{segment}`"));
                    return None;
                }
                if segments.contains(&Segment::Param(name.to_string())) {
                    self.sink.error(at, format!("the path has two parameters named `{name}`"));
                    return None;
                }
                segments.push(Segment::Param(name.to_string()));
            } else if !segment.is_empty()
                && segment
                    .chars()
                    .all(|character| character.is_ascii_lowercase() || character.is_ascii_digit() || "-_.".contains(character))
            {
                segments.push(Segment::Literal(segment.to_string()));
            } else {
                self.sink.error(
                    at,
                    format!("path segments are lowercase letters, digits, `-`, `_` and `.`, or a `:parameter`: `{segment}` in `{text}`"),
                );
                return None;
            }
        }
        Some(Path { segments })
    }

    fn endpoint(&mut self, method: Method, path: Path, detail: &EndpointDetail, at: &At) -> Option<Endpoint> {
        let actions = [
            ("list", &detail.list),
            ("get", &detail.get),
            ("create", &detail.create),
            ("update", &detail.update),
            ("delete", &detail.delete),
            ("run", &detail.run),
            ("redirect", &detail.redirect),
            ("account", &detail.account),
        ];
        let present: Vec<(&str, &String)> = actions.iter().filter_map(|(name, value)| value.as_ref().map(|value| (*name, value))).collect();
        let (action, argument) = match present.as_slice() {
            [single] => *single,
            [] => {
                self.sink.error(at, format!("an endpoint needs one action: {}", ACTIONS.join(", ")));
                return None;
            }
            many => {
                let names: Vec<&str> = many.iter().map(|(name, _)| *name).collect();
                self.sink.error(at, format!("an endpoint does one thing, and this one has {}", names.join(", ")));
                return None;
            }
        };
        if detail.auth && !self.require_auth(at) {
            return None;
        }
        if detail.policy.is_some() && !CRUD.contains(&action) {
            self.sink.error(
                &at.key("policy"),
                "a policy applies to `list`, `get`, `create`, `update` and `delete`; a function checks its own rules",
            );
        }
        if detail.status.is_some() && !matches!(action, "run" | "redirect") {
            self.sink.error(&at.key("status"), format!("the status of `{action}` is fixed"));
        }
        if !detail.query.is_empty() && action != "list" {
            self.sink.error(&at.key("query"), "`query` applies to `list`; the parameters of `run` come from the function");
        }
        if !detail.params.is_empty() && action != "run" {
            self.sink.error(&at.key("params"), "`params` applies to `run`: the path parameters of other actions are typed by the model");
        }

        let mut endpoint = match action {
            "run" => self.run_endpoint(method, path, argument, detail, at)?,
            "redirect" => self.redirect_endpoint(method, path, argument, detail.status, at)?,
            "account" => self.account_endpoint(method, path, argument, at)?,
            _ => {
                let verb = Crud::parse(action)?;
                if !self.require_model(argument, &at.key(action)) {
                    return None;
                }
                let query = if verb == Crud::List {
                    let params = self.compile_params(&detail.query, &at.key("query"), true);
                    self.check_filters(argument, &params, &at.key("query"))
                } else {
                    Vec::new()
                };
                let request = CrudRequest {
                    verb,
                    model: argument,
                    method,
                    path,
                    query,
                    auth: detail.auth,
                    policy: detail.policy.as_deref(),
                    description: None,
                };
                self.crud(request, at)?
            }
        };
        endpoint.auth |= detail.auth;
        endpoint.description.clone_from(&detail.description);
        Some(endpoint)
    }

    fn require_auth(&mut self, at: &At) -> bool {
        if self.auth.is_none() {
            // An `auth` section with errors has been reported already.
            if self.collected.auth.is_none() {
                self.sink.error_help(
                    at,
                    "this endpoint requires an account, and the project has no accounts",
                    Some("add `auth` to `features`".into()),
                );
            }
            return false;
        }
        true
    }

    /// Query parameters of a list must name fields of the model.
    fn check_filters(&mut self, model: &str, params: &[Param], at: &At) -> Vec<Param> {
        let Some(model) = self.model(model).cloned() else { return Vec::new() };
        let mut filters = Vec::new();
        for param in params {
            let at = at.key(&param.name);
            match model.field(&param.name) {
                Some(field) if filterable(field) => {
                    let expected = field.value_type().non_null().clone();
                    if param.ty == expected {
                        filters.push(param.clone());
                    } else {
                        self.sink.error(
                            &at,
                            format!("`{}` filters {}.{}, which is {expected}, not {}", param.name, model.name, field.name, param.ty),
                        );
                    }
                }
                Some(_) => self.sink.error(&at, format!("{}.{} cannot be used as a filter", model.name, param.name)),
                None => {
                    let help = did_you_mean(&param.name, model.fields.iter().map(|field| field.name.as_str()));
                    self.sink.error_help(
                        &at,
                        format!("a list filters by the fields of {}, which has no field `{}`", model.name, param.name),
                        help,
                    );
                }
            }
        }
        filters
    }

    fn crud(&mut self, request: CrudRequest<'_>, at: &At) -> Option<Endpoint> {
        let CrudRequest { verb, model, method, path, query, auth, policy, description } = request;
        let model = self.model(model)?.clone();
        if !verb.methods().contains(&method) {
            let expected: Vec<String> = verb.methods().iter().map(ToString::to_string).collect();
            self.sink.error(at, format!("`{}` answers {} requests, not {method}", verb.name(), expected.join(" or ")));
            return None;
        }

        let path_params: Vec<&str> = path.params().collect();
        let mut params = Vec::new();
        let mut id_param = String::new();
        match verb {
            Crud::List => {
                for name in &path_params {
                    match model.field(name) {
                        Some(field) if filterable(field) => {
                            params.push(Param {
                                name: (*name).to_string(),
                                ty: field.value_type().non_null().clone(),
                                optional: false,
                                rules: Vec::new(),
                            });
                        }
                        _ => {
                            self.sink.error(at, format!("the path parameter `:{name}` of a list must name a field of {}", model.name));
                            return None;
                        }
                    }
                }
            }
            Crud::Create => {
                if !path_params.is_empty() {
                    self.sink.error(at, "a create endpoint has no path parameters: the server assigns the id");
                    return None;
                }
            }
            Crud::Get | Crud::Update | Crud::Delete => {
                let [id] = path_params.as_slice() else {
                    self.sink.error(at, format!("`{}` needs exactly one path parameter, the record id, such as `/:id`", verb.name()));
                    return None;
                };
                id_param = (*id).to_string();
                params.push(Param { name: id_param.clone(), ty: Type::Uuid, optional: false, rules: Vec::new() });
            }
        }

        let body = match verb {
            Crud::Create => self.body_fields(&model, false),
            Crud::Update => self.body_fields(&model, true),
            _ => Vec::new(),
        };
        if verb == Crud::Create
            && let Some(owner) = &model.owner
            && !auth
        {
            self.sink.error_help(
                at,
                format!("creating a {} sets `{owner}` to the signed-in account, so the endpoint needs one", model.name),
                Some("add `auth: true`".into()),
            );
        }

        let policy = match policy {
            Some(name) => match self.policies.iter().find(|policy| policy.name == name) {
                Some(found) if found.model == model.name => Some(name.to_string()),
                Some(found) => {
                    self.sink.error(&at.key("policy"), format!("{name} is a policy for {}, not {}", found.model, model.name));
                    None
                }
                None => {
                    let help = did_you_mean(name, self.policies.iter().map(|policy| policy.name.as_str()));
                    self.sink.error_help(&at.key("policy"), format!("unknown policy `{name}`"), help);
                    None
                }
            },
            None => None,
        };

        let filters = params.iter().chain(&query).map(|param| param.name.clone()).collect();
        let (action, status) = match verb {
            Crud::List => (Action::List { model: model.name.clone(), filters }, 200),
            Crud::Get => (Action::Get { model: model.name.clone(), id_param }, 200),
            Crud::Create => (Action::Create { model: model.name.clone() }, 201),
            Crud::Update => (Action::Update { model: model.name.clone(), id_param }, 200),
            Crud::Delete => (Action::Delete { model: model.name.clone(), id_param }, 204),
        };
        Some(Endpoint { method, path, params, query, body, action, auth, policy, status, description })
    }

    /// The fields a client sends to create (`partial` false) or update a record.
    fn body_fields(&self, model: &Model, partial: bool) -> Vec<Param> {
        model
            .fields
            .iter()
            .filter(|field| {
                field.is_column() && field.generated.is_none() && field.visibility.writable() && model.owner.as_ref() != Some(&field.name)
            })
            .map(|field| Param {
                name: field.name.clone(),
                ty: field.value_type().non_null().clone(),
                optional: partial || !field.required_on_create(),
                rules: field.rules.clone(),
            })
            .collect()
    }

    fn run_endpoint(&mut self, method: Method, path: Path, function_name: &str, detail: &EndpointDetail, at: &At) -> Option<Endpoint> {
        let Some(function) = self.functions.iter().find(|function| function.name == function_name).cloned() else {
            let help = did_you_mean(function_name, self.functions.iter().map(|function| function.name.as_str()));
            self.sink.error_help(&at.key("run"), format!("unknown function `{function_name}`"), help);
            return None;
        };
        for name in detail.params.keys() {
            if !path.params().any(|param| param == name) {
                self.sink.error(&at.key("params").key(name), format!("the path has no parameter `:{name}`"));
            }
        }
        let from_query = matches!(method, Method::Get | Method::Delete);
        let mut params = Vec::new();
        let mut query = Vec::new();
        let mut body = Vec::new();
        let mut args = Vec::new();
        let mut valid = true;
        for name in path.params() {
            let Some(param) = function.params.iter().find(|param| param.name == name) else {
                let help = did_you_mean(name, function.params.iter().map(|param| param.name.as_str()));
                self.sink.error_help(at, format!("the path parameter `:{name}` is not a parameter of {}", function.name), help);
                valid = false;
                continue;
            };
            if param.optional || !matches!(param.ty, Type::String | Type::Int | Type::Uuid | Type::Date | Type::Enum(_)) {
                self.sink.error(
                    at,
                    format!(
                        "`{name}` is {} in {}: a path parameter is a string, int, uuid, date or enum, always present",
                        param_type(param),
                        function.name
                    ),
                );
                valid = false;
                continue;
            }
            if let Some(declared) = detail.params.get(name)
                && declared.trim() != param.ty.to_string()
            {
                self.sink.error(&at.key("params").key(name), format!("`{name}` is {} in {}", param.ty, function.name));
            }
            params.push(param.clone());
        }
        for param in &function.params {
            if !path.params().any(|name| name == param.name) {
                let request_type = match param.ty.non_null() {
                    Type::Model(model) => {
                        self.sink.error(at, format!("`{}` is a {model} record, which a request cannot carry: take its id", param.name));
                        valid = false;
                        continue;
                    }
                    other => other,
                };
                if from_query {
                    if matches!(request_type, Type::List(_) | Type::Json) {
                        self.sink.error(
                            at,
                            format!(
                                "{method} requests carry parameters in the query string, which cannot hold `{}` ({})",
                                param.name, param.ty
                            ),
                        );
                        valid = false;
                        continue;
                    }
                    query.push(param.clone());
                } else {
                    body.push(param.clone());
                }
            }
            args.push(Assignment { field: param.name.clone(), value: Expr::var(&param.name, param_type(param)) });
        }
        if !valid {
            return None;
        }
        let status = detail.status.unwrap_or(if function.returns.is_some() { 200 } else { 204 });
        if !(200..=299).contains(&status) {
            self.sink.error(&at.key("status"), format!("a successful status is between 200 and 299, not {status}"));
        } else if status == 204 && function.returns.is_some() {
            self.sink.error(&at.key("status"), format!("204 has no body, and {} returns a value", function.name));
        }
        Some(Endpoint {
            method,
            path,
            params,
            query,
            body,
            action: Action::Run { function: function.name, args },
            auth: false,
            policy: None,
            status,
            description: None,
        })
    }

    fn redirect_endpoint(&mut self, method: Method, path: Path, location: &str, status: Option<u16>, at: &At) -> Option<Endpoint> {
        if !(location.starts_with('/') || location.starts_with("https://") || location.starts_with("http://")) {
            self.sink.error(&at.key("redirect"), format!("redirect to a path (`/login`) or a URL (`https://...`), not `{location}`"));
            return None;
        }
        if path.params().next().is_some() {
            self.sink.error(at, "a redirect has no path parameters");
            return None;
        }
        let status = status.unwrap_or(302);
        if ![301, 302, 303, 307, 308].contains(&status) {
            self.sink.error(&at.key("status"), format!("a redirect status is 301, 302, 303, 307 or 308, not {status}"));
        }
        Some(Endpoint {
            method,
            path,
            params: Vec::new(),
            query: Vec::new(),
            body: Vec::new(),
            action: Action::Redirect { location: location.to_string() },
            auth: false,
            policy: None,
            status,
            description: None,
        })
    }

    fn account_endpoint(&mut self, method: Method, path: Path, operation: &str, at: &At) -> Option<Endpoint> {
        let Some(operation) = AccountAction::parse(operation) else {
            let help = did_you_mean(operation, ACCOUNT).or_else(|| Some(format!("operations: {}", ACCOUNT.join(", "))));
            self.sink.error_help(&at.key("account"), format!("unknown account operation `{operation}`"), help);
            return None;
        };
        if !self.require_auth(at) {
            return None;
        }
        let auth = self.auth.clone()?;
        let model = self.model(&auth.model)?.clone();
        let expected = if operation == AccountAction::Me { Method::Get } else { Method::Post };
        if method != expected {
            self.sink.error(at, format!("this account operation answers {expected} requests, not {method}"));
            return None;
        }
        if path.params().next().is_some() {
            self.sink.error(at, "an account endpoint has no path parameters");
            return None;
        }
        let identifier = model.field(&auth.identifier)?;
        let (body, status, signed_in) = match operation {
            AccountAction::Register => (self.body_fields(&model, false), 201, false),
            AccountAction::Login => (
                vec![
                    Param {
                        name: identifier.name.clone(),
                        ty: identifier.value_type().non_null().clone(),
                        optional: false,
                        rules: Vec::new(),
                    },
                    Param { name: auth.password.clone(), ty: Type::String, optional: false, rules: Vec::new() },
                ],
                200,
                false,
            ),
            AccountAction::Logout => (Vec::new(), 204, true),
            AccountAction::Me => (Vec::new(), 200, true),
        };
        Some(Endpoint {
            method,
            path,
            params: Vec::new(),
            query: Vec::new(),
            body,
            action: Action::Account { operation },
            auth: signed_in,
            policy: None,
            status,
            description: None,
        })
    }

    /// The CRUD endpoints of a `resources` entry.
    fn resource(&mut self, model_name: &str, spec: &codabra_config::ResourceSpec, at: &At) -> Vec<(Endpoint, At)> {
        if !self.require_model(model_name, at) {
            return Vec::new();
        }
        let base_text = spec.path.clone().unwrap_or_else(|| format!("/api/{}", naming::collection_segment(model_name)));
        let Some(base) = self.parse_path(&base_text, &at.key("path")) else { return Vec::new() };
        if base.params().next().is_some() {
            self.sink.error(&at.key("path"), "a resource path has no parameters: declare nested endpoints under `endpoints`");
            return Vec::new();
        }

        let mut verbs = Vec::new();
        match &spec.only {
            Some(only) => {
                for (index, written) in only.iter().enumerate() {
                    match Crud::parse(written) {
                        Some(verb) if !verbs.contains(&verb) => verbs.push(verb),
                        Some(_) => self.sink.warning(&at.key("only").index(index), format!("`{written}` is listed twice")),
                        None => {
                            let help = did_you_mean(written, CRUD).or_else(|| Some(format!("actions: {}", CRUD.join(", "))));
                            self.sink.error_help(&at.key("only").index(index), format!("unknown action `{written}`"), help);
                        }
                    }
                }
            }
            None => verbs.extend([Crud::List, Crud::Get, Crud::Create, Crud::Update, Crud::Delete]),
        }

        let mut authenticated = Vec::new();
        match &spec.auth {
            Some(BoolOrList::Bool(true)) => authenticated.clone_from(&verbs),
            Some(BoolOrList::Bool(false)) | None => {}
            Some(BoolOrList::List(names)) => {
                for (index, written) in names.iter().enumerate() {
                    match Crud::parse(written) {
                        Some(verb) if verbs.contains(&verb) => authenticated.push(verb),
                        Some(_) => {
                            self.sink.error(&at.key("auth").index(index), format!("`{written}` is not among the actions of this resource"))
                        }
                        None => {
                            let help = did_you_mean(written, CRUD);
                            self.sink.error_help(&at.key("auth").index(index), format!("unknown action `{written}`"), help);
                        }
                    }
                }
            }
        }
        if !authenticated.is_empty() && !self.require_auth(&at.key("auth")) {
            return Vec::new();
        }

        let filters: IndexMap<String, ParamSpec> = spec
            .filters
            .iter()
            .filter_map(|name| {
                let field = self.model(model_name)?.field(name)?;
                Some((name.clone(), ParamSpec::Short(field.value_type().non_null().to_string())))
            })
            .collect();
        for (index, name) in spec.filters.iter().enumerate() {
            if !filters.contains_key(name) {
                let model = self.model(model_name).cloned();
                let help = model.as_ref().and_then(|model| did_you_mean(name, model.fields.iter().map(|field| field.name.as_str())));
                self.sink.error_help(&at.key("filters").index(index), format!("{model_name} has no field `{name}`"), help);
            }
        }
        if !spec.filters.is_empty() && !verbs.contains(&Crud::List) {
            self.sink.error(&at.key("filters"), "filters apply to `list`, which this resource does not expose");
        }
        let params = self.compile_params(&filters, &at.key("filters"), true);
        let query = self.check_filters(model_name, &params, &at.key("filters"));

        let mut endpoints = Vec::new();
        for verb in verbs {
            let mut path = base.clone();
            if matches!(verb, Crud::Get | Crud::Update | Crud::Delete) {
                path.segments.push(Segment::Param("id".into()));
            }
            let request = CrudRequest {
                verb,
                model: model_name,
                method: verb.methods()[0],
                path,
                query: if verb == Crud::List { query.clone() } else { Vec::new() },
                auth: authenticated.contains(&verb),
                policy: spec.policy.as_deref(),
                description: None,
            };
            if let Some(endpoint) = self.crud(request, at) {
                endpoints.push((endpoint, at.clone()));
            }
        }
        endpoints
    }
}

fn filterable(field: &codabra_ir::Field) -> bool {
    field.is_column() && !matches!(field.ty, Type::Password | Type::Json | Type::Text)
}
