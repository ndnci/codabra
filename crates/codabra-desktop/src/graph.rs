//! The overview of an application as a graph: what the canvas draws, without GPUI, so that it
//! can be tested.
//!
//! Three columns read from left to right: the HTTP API of each model, the models, and the
//! functions. Edges say which endpoints serve which model, how models relate, which functions
//! touch which models, and which model events start which functions.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use codabra_ir::{Action, Application, Endpoint, Field, Model, Relation, Step};

/// Width of every node, in canvas units (pixels at zoom 1).
pub const NODE_WIDTH: f32 = 270.;
const HEADER: f32 = 46.;
const LINE: f32 = 22.;
const PADDING: f32 = 10.;
const COLUMN_GAP: f32 = 120.;
const ROW_GAP: f32 = 36.;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    Api,
    Model,
    Function,
}

/// What a line of a node shows, so the canvas can colour it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Plain,
    /// A key, a method, a trigger.
    Strong,
    Muted,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub text: String,
    pub detail: String,
    pub tone: Tone,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    /// `model:Task`, `api:Task`, `function:PublishPost`: stable across reloads, which is what
    /// the saved layout is keyed by.
    pub id: String,
    pub kind: Kind,
    pub title: String,
    pub subtitle: String,
    pub lines: Vec<Line>,
    pub x: f32,
    pub y: f32,
}

impl Node {
    pub fn height(&self) -> f32 {
        HEADER + self.lines.len() as f32 * LINE + PADDING
    }

    /// The vertical centre of line `index`, from the top of the node.
    pub fn line_center(&self, index: usize) -> f32 {
        HEADER + index as f32 * LINE + LINE / 2.
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum EdgeKind {
    /// API → model.
    Serves,
    /// Model → model, from a belongs-to field.
    Relation,
    /// Function → model it creates, updates, deletes or reads.
    Touches,
    /// Model → function run on one of its events.
    Event,
    /// Function → function it calls.
    Calls,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edge {
    pub from: String,
    pub to: String,
    pub kind: EdgeKind,
    pub label: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Graph {
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
}

impl Graph {
    pub fn node(&self, id: &str) -> Option<&Node> {
        self.nodes.iter().find(|node| node.id == id)
    }

    /// Moves nodes to the positions saved for them; the others keep the computed layout.
    pub fn place(&mut self, positions: &BTreeMap<String, (f32, f32)>) {
        for node in &mut self.nodes {
            if let Some(&(x, y)) = positions.get(&node.id) {
                node.x = x;
                node.y = y;
            }
        }
    }

    /// The smallest rectangle holding every node: `(left, top, right, bottom)`.
    pub fn extent(&self) -> (f32, f32, f32, f32) {
        self.nodes.iter().fold((f32::MAX, f32::MAX, f32::MIN, f32::MIN), |(l, t, r, b), node| {
            (l.min(node.x), t.min(node.y), r.max(node.x + NODE_WIDTH), b.max(node.y + node.height()))
        })
    }
}

/// The graph of `app`, laid out in columns.
pub fn build(app: &Application) -> Graph {
    let mut graph = Graph::default();
    let mut endpoints: BTreeMap<&str, Vec<&Endpoint>> = BTreeMap::new();
    let mut runs: BTreeMap<&str, Vec<&Endpoint>> = BTreeMap::new();
    for endpoint in &app.endpoints {
        match &endpoint.action {
            Action::List { model, .. }
            | Action::Get { model, .. }
            | Action::Create { model }
            | Action::Update { model, .. }
            | Action::Delete { model, .. } => endpoints.entry(model).or_default().push(endpoint),
            Action::Account { .. } => {
                if let Some(auth) = &app.auth {
                    endpoints.entry(auth.model.as_str()).or_default().push(endpoint);
                }
            }
            Action::Run { function, .. } => runs.entry(function).or_default().push(endpoint),
            Action::Redirect { .. } => {}
        }
    }

    for model in &app.models {
        graph.nodes.push(model_node(app, model));
        for field in &model.fields {
            if let Some(Relation::BelongsTo { model: target }) = &field.relation {
                graph.edges.push(Edge {
                    from: format!("model:{}", model.name),
                    to: format!("model:{target}"),
                    kind: EdgeKind::Relation,
                    label: field.name.clone(),
                });
            }
        }
        if let Some(list) = endpoints.get(model.name.as_str()) {
            let policy = list.iter().find_map(|endpoint| endpoint.policy.clone());
            let mut lines: Vec<Line> = list
                .iter()
                .map(|endpoint| Line {
                    text: format!("{} {}", endpoint.method, endpoint.path),
                    detail: if endpoint.auth { "auth".into() } else { String::new() },
                    tone: Tone::Plain,
                })
                .collect();
            if let Some(policy) = policy {
                lines.push(Line { text: format!("policy {policy}"), detail: String::new(), tone: Tone::Muted });
            }
            graph.nodes.push(Node {
                id: format!("api:{}", model.name),
                kind: Kind::Api,
                title: format!("{} API", model.name),
                subtitle: format!("{} endpoint{}", list.len(), if list.len() == 1 { "" } else { "s" }),
                lines,
                x: 0.,
                y: 0.,
            });
            graph.edges.push(Edge {
                from: format!("api:{}", model.name),
                to: format!("model:{}", model.name),
                kind: EdgeKind::Serves,
                label: String::new(),
            });
        }
    }

    for function in &app.functions {
        let mut lines = Vec::new();
        for endpoint in runs.get(function.name.as_str()).into_iter().flatten() {
            lines.push(Line {
                text: format!("{} {}", endpoint.method, endpoint.path),
                detail: if endpoint.auth { "auth".into() } else { String::new() },
                tone: Tone::Strong,
            });
        }
        for handler in app.events.iter().filter(|handler| handler.function == function.name) {
            lines.push(Line {
                text: format!("on {}.{}", handler.model, event_name(handler.event)),
                detail: String::new(),
                tone: Tone::Strong,
            });
            graph.edges.push(Edge {
                from: format!("model:{}", handler.model),
                to: format!("function:{}", function.name),
                kind: EdgeKind::Event,
                label: event_name(handler.event).into(),
            });
        }
        for param in &function.params {
            lines.push(Line { text: param.name.clone(), detail: param.ty.to_string(), tone: Tone::Plain });
        }
        let mut touched = BTreeMap::new();
        let mut called = BTreeSet::new();
        visit(&function.steps, &mut touched, &mut called);
        for (model, verbs) in touched {
            graph.edges.push(Edge {
                from: format!("function:{}", function.name),
                to: format!("model:{model}"),
                kind: EdgeKind::Touches,
                label: verbs.into_iter().collect::<Vec<_>>().join(", "),
            });
        }
        for callee in called {
            graph.edges.push(Edge {
                from: format!("function:{}", function.name),
                to: format!("function:{callee}"),
                kind: EdgeKind::Calls,
                label: "calls".into(),
            });
        }
        graph.nodes.push(Node {
            id: format!("function:{}", function.name),
            kind: Kind::Function,
            title: function.name.clone(),
            subtitle: function.returns.as_ref().map_or_else(|| "function".into(), |ty| format!("returns {ty}")),
            lines,
            x: 0.,
            y: 0.,
        });
    }
    graph.edges.retain(|edge| graph.nodes.iter().any(|n| n.id == edge.to) && graph.nodes.iter().any(|n| n.id == edge.from));
    layout(&mut graph, app);
    graph
}

fn model_node(app: &Application, model: &Model) -> Node {
    let mut lines = Vec::new();
    for field in &model.fields {
        lines.push(field_line(model, field));
    }
    let subtitle = match &app.auth {
        Some(auth) if auth.model == model.name => format!("{} · accounts", model.table),
        _ => model.table.clone(),
    };
    Node { id: format!("model:{}", model.name), kind: Kind::Model, title: model.name.clone(), subtitle, lines, x: 0., y: 0. }
}

fn field_line(model: &Model, field: &Field) -> Line {
    let mut detail = match &field.relation {
        Some(Relation::BelongsTo { model }) => format!("→ {model}"),
        Some(Relation::HasMany { model, .. }) => format!("← {model}[]"),
        Some(Relation::ManyToMany { model }) => format!("↔ {model}[]"),
        None => field.ty.to_string(),
    };
    if field.optional {
        detail.push('?');
    }
    if field.unique {
        detail.push_str(" · unique");
    }
    let tone = if field.name == "id" || model.owner.as_deref() == Some(field.name.as_str()) {
        Tone::Strong
    } else if field.generated.is_some() {
        Tone::Muted
    } else {
        Tone::Plain
    };
    Line { text: field.name.clone(), detail, tone }
}

fn event_name(event: codabra_ir::ModelEvent) -> &'static str {
    match event {
        codabra_ir::ModelEvent::Created => "created",
        codabra_ir::ModelEvent::Updated => "updated",
        codabra_ir::ModelEvent::Deleted => "deleted",
    }
}

/// The models a block of steps touches, with what it does to each, and the functions it calls.
fn visit<'a>(steps: &'a [Step], touched: &mut BTreeMap<&'a str, BTreeSet<&'static str>>, called: &mut BTreeSet<&'a str>) {
    for step in steps {
        match step {
            Step::Find { model, .. } | Step::List { model, .. } => {
                touched.entry(model).or_default().insert("reads");
            }
            Step::Create { model, .. } => {
                touched.entry(model).or_default().insert("creates");
            }
            Step::Update { model, .. } => {
                touched.entry(model).or_default().insert("updates");
            }
            Step::Delete { model, .. } => {
                touched.entry(model).or_default().insert("deletes");
            }
            Step::If { then, otherwise, .. } => {
                visit(then, touched, called);
                visit(otherwise, touched, called);
            }
            Step::Call { function, .. } => {
                called.insert(function);
            }
            _ => {}
        }
    }
}

/// Columns: APIs, models, functions. Models are ordered so that a model comes after the models
/// it belongs to; each API sits level with its model, each function level with the models it
/// is linked to; then each column is spread so nothing overlaps.
fn layout(graph: &mut Graph, app: &Application) {
    let order = model_order(app);
    let x_of = |kind: Kind| match kind {
        Kind::Api => 0.,
        Kind::Model => NODE_WIDTH + COLUMN_GAP,
        Kind::Function => 2. * (NODE_WIDTH + COLUMN_GAP),
    };
    let mut y = 0.;
    let mut model_y: HashMap<String, f32> = HashMap::new();
    for name in &order {
        if let Some(node) = graph.nodes.iter_mut().find(|node| node.id == format!("model:{name}")) {
            node.x = x_of(Kind::Model);
            node.y = y;
            model_y.insert(node.id.clone(), y);
            y += node.height() + ROW_GAP;
        }
    }
    let edges = graph.edges.clone();
    for kind in [Kind::Api, Kind::Function] {
        let mut wanted: Vec<(f32, usize)> = Vec::new();
        for (index, node) in graph.nodes.iter().enumerate().filter(|(_, node)| node.kind == kind) {
            let linked: Vec<f32> = edges
                .iter()
                .filter_map(|edge| {
                    if edge.from == node.id {
                        model_y.get(&edge.to)
                    } else if edge.to == node.id {
                        model_y.get(&edge.from)
                    } else {
                        None
                    }
                })
                .copied()
                .collect();
            let target = if linked.is_empty() { f32::MAX } else { linked.iter().sum::<f32>() / linked.len() as f32 };
            wanted.push((target, index));
        }
        wanted.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let mut floor = 0.;
        for (target, index) in wanted {
            let node = &mut graph.nodes[index];
            node.x = x_of(kind);
            node.y = if target == f32::MAX { floor } else { target.max(floor) };
            floor = node.y + node.height() + ROW_GAP;
        }
    }
}

/// Model names, each after the models it belongs to, otherwise in declaration order.
fn model_order(app: &Application) -> Vec<String> {
    let mut placed: Vec<String> = Vec::new();
    let mut pending: Vec<&Model> = app.models.iter().collect();
    while !pending.is_empty() {
        let ready = pending.iter().position(|model| {
            model.fields.iter().all(|field| match &field.relation {
                Some(Relation::BelongsTo { model: target }) => {
                    target == &model.name || placed.contains(target) || app.model(target).is_none()
                }
                _ => true,
            })
        });
        // A cycle of belongs-to relations: take the first one left.
        let model = pending.remove(ready.unwrap_or(0));
        placed.push(model.name.clone());
    }
    placed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blog() -> Application {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/blog");
        let compilation = codabra_compiler::compile_dir(&root, &codabra_engine::Pack::names(&root)).unwrap();
        compilation.application.unwrap()
    }

    #[test]
    fn draws_the_models_their_api_and_the_functions() {
        let graph = build(&blog());
        let ids: Vec<&str> = graph.nodes.iter().map(|node| node.id.as_str()).collect();
        for id in ["model:Account", "model:Post", "api:Post", "api:Account", "function:PublishPost", "function:StampPublication"] {
            assert!(ids.contains(&id), "{id} in {ids:?}");
        }
        let has = |from: &str, to: &str, kind: EdgeKind| graph.edges.iter().any(|e| e.from == from && e.to == to && e.kind == kind);
        assert!(has("api:Post", "model:Post", EdgeKind::Serves));
        assert!(has("model:Post", "model:Account", EdgeKind::Relation));
        assert!(has("function:PublishPost", "model:Post", EdgeKind::Touches));
        assert!(has("model:Post", "function:StampPublication", EdgeKind::Event));
        let publish = graph.node("function:PublishPost").unwrap();
        assert_eq!(publish.lines[0].text, "POST /api/posts/:id/publish");
    }

    #[test]
    fn lays_out_columns_without_overlaps() {
        let graph = build(&blog());
        let account = graph.node("model:Account").unwrap();
        let post = graph.node("model:Post").unwrap();
        assert!(account.y < post.y, "a model comes after the models it belongs to");
        for kind in [Kind::Api, Kind::Model, Kind::Function] {
            let mut column: Vec<&Node> = graph.nodes.iter().filter(|node| node.kind == kind).collect();
            column.sort_by(|a, b| a.y.total_cmp(&b.y));
            for pair in column.windows(2) {
                assert!(pair[0].y + pair[0].height() <= pair[1].y, "{} overlaps {}", pair[0].id, pair[1].id);
            }
        }
        assert!(graph.node("api:Post").unwrap().x < post.x && post.x < graph.node("function:PublishPost").unwrap().x);
    }

    #[test]
    fn saved_positions_win() {
        let mut graph = build(&blog());
        graph.place(&BTreeMap::from([("model:Post".to_owned(), (-40., 900.))]));
        let post = graph.node("model:Post").unwrap();
        assert_eq!((post.x, post.y), (-40., 900.));
    }
}
