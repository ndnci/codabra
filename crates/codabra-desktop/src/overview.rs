//! The overview: the whole application on a canvas. APIs, models and functions are cards;
//! curves say which endpoints serve which model, how models relate, which functions touch
//! which models and which events start them. Drag a card to move it (the layout is kept in
//! the project), drag the background to pan, Ctrl or Cmd and the wheel to zoom.

use gpui::{
    Bounds, Context, FontWeight, Hsla, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PathBuilder, Pixels, Point, Role,
    ScrollEvent, SharedString, Window, canvas, div, fill, point, prelude::*, px, rems, size,
};

use crate::graph::{EdgeKind, Graph, Kind, NODE_WIDTH, Node, Tone as LineTone};
use crate::project::ProjectView;
use crate::theme::{Theme, Tone};
use crate::ui::{self, icon, icon_button};

const MIN_ZOOM: f32 = 0.25;
const MAX_ZOOM: f32 = 2.0;
const HEADER: f32 = 46.;

/// The view of the canvas: how far it is panned and zoomed, and what is being dragged.
#[derive(Default)]
pub struct Canvas {
    pub pan: Point<f32>,
    pub zoom: f32,
    pub selected: Option<String>,
    /// Fit the graph to the view at the next paint.
    pub fit_pending: bool,
    drag: Option<Drag>,
    /// Size of the canvas at the last paint, and where it is in the window.
    bounds: Option<Bounds<Pixels>>,
}

enum Drag {
    Pan { from: Point<Pixels>, start: Point<f32> },
    Node { id: String, from: Point<Pixels>, start: (f32, f32), moved: bool },
}

impl Canvas {
    pub fn new() -> Canvas {
        Canvas { zoom: 1., fit_pending: true, ..Canvas::default() }
    }

    fn to_screen(&self, x: f32, y: f32) -> Point<f32> {
        point(x * self.zoom + self.pan.x, y * self.zoom + self.pan.y)
    }

    /// Fits `graph` in the canvas, at most at full size.
    fn fit(&mut self, graph: &Graph) {
        let Some(bounds) = self.bounds else { return };
        self.fit_pending = false;
        if graph.nodes.is_empty() {
            self.zoom = 1.;
            self.pan = point(40., 40.);
            return;
        }
        let (left, top, right, bottom) = graph.extent();
        let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
        // Room for the toolbar above and the legend below.
        let (margin, top_room, bottom_room) = (48., 72., 150.);
        let zoom = ((width - 2. * margin) / (right - left)).min((height - top_room - bottom_room) / (bottom - top)).clamp(MIN_ZOOM, 1.);
        self.zoom = zoom;
        self.pan = point(
            (width - (right - left) * zoom) / 2. - left * zoom,
            top_room + ((height - top_room - bottom_room - (bottom - top) * zoom) / 2.).max(0.) - top * zoom,
        );
    }

    /// Zooms by `factor` keeping the point `at` (in the canvas) still.
    fn zoom_at(&mut self, factor: f32, at: Point<f32>) {
        let zoom = (self.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        let ratio = zoom / self.zoom;
        self.pan = point(at.x - (at.x - self.pan.x) * ratio, at.y - (at.y - self.pan.y) * ratio);
        self.zoom = zoom;
    }

    fn center(&self) -> Point<f32> {
        self.bounds.map_or(point(400., 300.), |b| point(f32::from(b.size.width) / 2., f32::from(b.size.height) / 2.))
    }

    fn local(&self, position: Point<Pixels>) -> Point<f32> {
        let origin = self.bounds.map_or(point(px(0.), px(0.)), |b| b.origin);
        point(f32::from(position.x - origin.x), f32::from(position.y - origin.y))
    }
}

fn kind_tone(kind: Kind, theme: &Theme) -> Tone {
    match kind {
        Kind::Api => theme.api,
        Kind::Model => theme.model,
        Kind::Function => theme.function,
    }
}

fn kind_icon(kind: Kind) -> &'static str {
    match kind {
        Kind::Api => "external",
        Kind::Model => "storage",
        Kind::Function => "bolt",
    }
}

pub fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Api => "API",
        Kind::Model => "Model",
        Kind::Function => "Function",
    }
}

fn edge_color(kind: EdgeKind, theme: &Theme) -> Hsla {
    match kind {
        EdgeKind::Serves => theme.api.fg,
        EdgeKind::Relation => theme.model.fg,
        EdgeKind::Touches | EdgeKind::Calls => theme.function.fg,
        EdgeKind::Event => theme.warning.fg,
    }
}

pub fn edge_name(kind: EdgeKind) -> &'static str {
    match kind {
        EdgeKind::Serves => "serves",
        EdgeKind::Relation => "belongs to",
        EdgeKind::Touches => "reads or writes",
        EdgeKind::Event => "starts on an event",
        EdgeKind::Calls => "calls",
    }
}

/// A curve to draw, in canvas coordinates relative to the canvas' top left.
struct Curve {
    from: Point<f32>,
    c1: Point<f32>,
    c2: Point<f32>,
    to: Point<f32>,
    /// Direction the arrow points to at `to`: +1 to the right, -1 to the left.
    arrow: f32,
    color: Hsla,
    width: f32,
    label: String,
}

fn curves(graph: &Graph, view: &Canvas, theme: &Theme) -> Vec<Curve> {
    let z = view.zoom;
    let mut list = Vec::new();
    for edge in &graph.edges {
        let (Some(from), Some(to)) = (graph.node(&edge.from), graph.node(&edge.to)) else { continue };
        let focus = view.selected.as_deref().is_none_or(|selected| selected == edge.from || selected == edge.to);
        let from_y = match edge.kind {
            // From the field of the relation.
            EdgeKind::Relation => {
                from.lines.iter().position(|line| line.text == edge.label).map_or(HEADER / 2., |index| from.line_center(index))
            }
            _ => HEADER / 2.,
        };
        let to_y = HEADER / 2.;
        let forward = to.x >= from.x + NODE_WIDTH;
        let backward = to.x + NODE_WIDTH <= from.x;
        let (start, end, c1, c2, arrow) = if forward || backward {
            let (sx, ex) = if forward { (from.x + NODE_WIDTH, to.x) } else { (from.x, to.x + NODE_WIDTH) };
            let sign = if forward { 1. } else { -1. };
            let reach = ((ex - sx).abs() / 2.).max(40.);
            let start = (sx, from.y + from_y);
            let end = (ex, to.y + to_y);
            (start, end, (sx + sign * reach, start.1), (ex - sign * reach, end.1), sign)
        } else {
            // Same column: a loop on the right side.
            let sx = from.x + NODE_WIDTH;
            let ex = to.x + NODE_WIDTH;
            let reach = 50. + ((to.y - from.y).abs() / 8.).min(60.);
            let start = (sx, from.y + from_y);
            let end = (ex, to.y + to_y);
            (start, end, (sx.max(ex) + reach, start.1), (sx.max(ex) + reach, end.1), -1.)
        };
        let color = edge_color(edge.kind, theme);
        list.push(Curve {
            from: view.to_screen(start.0, start.1),
            c1: view.to_screen(c1.0, c1.1),
            c2: view.to_screen(c2.0, c2.1),
            to: view.to_screen(end.0, end.1),
            arrow,
            color: if focus { color } else { color.opacity(0.25) },
            width: if focus && view.selected.is_some() { 2.2 } else { 1.5 } * z.max(0.6),
            label: if focus { edge.label.clone() } else { String::new() },
        });
    }
    list
}

/// The point of a cubic curve at `t`.
fn bezier(c: &Curve, t: f32) -> Point<f32> {
    let u = 1. - t;
    let (a, b, d, e) = (u * u * u, 3. * u * u * t, 3. * u * t * t, t * t * t);
    point(a * c.from.x + b * c.c1.x + d * c.c2.x + e * c.to.x, a * c.from.y + b * c.c1.y + d * c.c2.y + e * c.to.y)
}

impl ProjectView {
    pub fn render_overview(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = ui::theme(cx).clone();
        if self.canvas.fit_pending && self.canvas.bounds.is_some() {
            let graph = self.ws.graph.clone();
            self.canvas.fit(&graph);
        }
        let graph = &self.ws.graph;
        let view = &self.canvas;
        let z = view.zoom;
        let lines = curves(graph, view, &theme);
        let entity = cx.entity();
        let grid = theme.grid;
        let step = if z >= 0.5 { 24. * z } else { 48. * z };
        let pan = view.pan;

        let labels: Vec<_> = lines
            .iter()
            .filter(|curve| !curve.label.is_empty() && z >= 0.5)
            .map(|curve| {
                let at = bezier(curve, 0.5);
                div().absolute().left(px(at.x - 40.)).top(px(at.y - 9.)).w(px(80.)).flex().justify_center().child(
                    div()
                        .px(px(5.))
                        .rounded(px(4.))
                        .bg(theme.bg)
                        .text_color(curve.color)
                        .text_size(px(10.5 * z.max(0.8)))
                        .whitespace_nowrap()
                        .child(curve.label.clone()),
                )
            })
            .collect();

        let nodes: Vec<_> = graph.nodes.iter().map(|node| self.render_node(node, &theme, cx)).collect();

        let empty = graph.nodes.is_empty();
        let stale = !empty && self.ws.compilation.has_errors();
        let canvas_layer = canvas(
            move |bounds, _, cx| {
                entity.update(cx, |view, _| {
                    let first = view.canvas.bounds.is_none();
                    view.canvas.bounds = Some(bounds);
                    first
                })
            },
            move |bounds, first, window, _| {
                if first {
                    window.refresh();
                }
                // The dotted grid, moving with the canvas.
                let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                let start_x = pan.x.rem_euclid(step);
                let start_y = pan.y.rem_euclid(step);
                let dot = (1.6 * z.max(0.7)).max(1.);
                let mut y = start_y;
                while y < height {
                    let mut x = start_x;
                    while x < width {
                        window.paint_quad(fill(Bounds::new(bounds.origin + point(px(x), px(y)), size(px(dot), px(dot))), grid));
                        x += step;
                    }
                    y += step;
                }
                for curve in &lines {
                    let at = |p: Point<f32>| bounds.origin + point(px(p.x), px(p.y));
                    let mut path = PathBuilder::stroke(px(curve.width));
                    path.move_to(at(curve.from));
                    path.cubic_bezier_to(at(curve.to), at(curve.c1), at(curve.c2));
                    if let Ok(path) = path.build() {
                        window.paint_path(path, curve.color);
                    }
                    let head = 7. * z.max(0.6);
                    let tip = curve.to;
                    let back = tip.x - curve.arrow * head;
                    let mut arrow = PathBuilder::fill();
                    arrow.move_to(at(tip));
                    arrow.line_to(at(point(back, tip.y - head * 0.55)));
                    arrow.line_to(at(point(back, tip.y + head * 0.55)));
                    arrow.close();
                    if let Ok(arrow) = arrow.build() {
                        window.paint_path(arrow, curve.color);
                    }
                }
            },
        )
        .absolute()
        .size_full();

        div()
            .id("overview")
            .role(Role::Group)
            .aria_label("Overview of the application")
            .relative()
            .flex_1()
            .min_w(px(0.))
            .h_full()
            .overflow_hidden()
            .bg(theme.bg)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|view, event: &MouseDownEvent, _, cx| {
                    view.canvas.drag = Some(Drag::Pan { from: event.position, start: view.canvas.pan });
                    view.canvas.selected = None;
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(Self::canvas_mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::canvas_mouse_up))
            .on_scroll(cx.listener(|view, event: &ScrollEvent, window, cx| {
                let delta = event.delta.pixel_delta(window.line_height());
                if event.modifiers.control || event.modifiers.platform {
                    let at = view.canvas.local(event.position);
                    view.canvas.zoom_at((1. + f32::from(delta.y) * 0.0025).clamp(0.5, 1.5), at);
                } else {
                    view.canvas.pan = point(view.canvas.pan.x + f32::from(delta.x), view.canvas.pan.y + f32::from(delta.y));
                }
                cx.notify();
            }))
            .child(canvas_layer)
            .children(labels)
            .children(nodes)
            .when(empty, |el| {
                el.child(
                    div().absolute().size_full().flex().items_center().justify_center().child(
                        ui::card(cx)
                            .max_w(rems(26.))
                            .items_center()
                            .child(icon("squares", 2., theme.text_faint))
                            .child(ui::heading("Nothing to draw yet", 2, cx))
                            .child(ui::muted(
                                if self.ws.compilation.has_errors() {
                                    "The project has errors: fix them in Files and the overview appears."
                                } else {
                                    "Add a model in Files: it appears here with its API and its relations."
                                },
                                cx,
                            )),
                    ),
                )
            })
            .when(stale, |el| {
                el.child(div().id("stale").role(Role::Status).absolute().top(rems(0.75)).left(rems(0.75)).child(ui::badge(
                    theme.warning,
                    "alert",
                    "The specification has problems: this is its last valid state",
                )))
            })
            .child(self.overview_toolbar(&theme, cx))
            .child(legend(&theme, cx))
            .when_some(self.canvas.selected.clone(), |el, id| el.children(self.detail_panel(&id, &theme, window, cx)))
    }

    fn render_node(&self, node: &Node, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let z = self.canvas.zoom;
        let at = self.canvas.to_screen(node.x, node.y);
        let tone = kind_tone(node.kind, theme);
        let selected = self.canvas.selected.as_deref() == Some(node.id.as_str());
        let dimmed = self.canvas.selected.as_ref().is_some_and(|selected| {
            selected != &node.id
                && !self.ws.graph.edges.iter().any(|e| (&e.from == selected && e.to == node.id) || (&e.to == selected && e.from == node.id))
        });
        let id = node.id.clone();
        let detail_font = crate::assets::CODE_FONT;
        div()
            .id(SharedString::from(format!("node-{}", node.id)))
            .role(Role::Group)
            .aria_label(SharedString::from(format!("{} {}: {}", kind_name(node.kind), node.title, node.subtitle)))
            .absolute()
            .left(px(at.x))
            .top(px(at.y))
            .w(px(NODE_WIDTH * z))
            .h(px(node.height() * z))
            .overflow_hidden()
            .rounded(px(10. * z))
            .bg(theme.surface)
            .border_1()
            .border_color(if selected { theme.accent } else { theme.border_strong })
            .when(selected, |el| el.border_2())
            .shadow_sm()
            .when(dimmed, |el| el.opacity(0.45))
            .cursor_grab()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |view, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    if let Some(node) = view.ws.graph.node(&id) {
                        view.canvas.drag = Some(Drag::Node { id: id.clone(), from: event.position, start: (node.x, node.y), moved: false });
                    }
                    view.canvas.selected = Some(id.clone());
                    cx.notify();
                }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(9. * z))
                    .h(px(HEADER * z))
                    .px(px(12. * z))
                    .bg(tone.bg)
                    .border_b_1()
                    .border_color(theme.border)
                    .child(icon(kind_icon(node.kind), 1.05 * z, tone.fg))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w(px(0.))
                            .child(
                                div()
                                    .text_size(px(14. * z))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.text)
                                    .whitespace_nowrap()
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .child(node.title.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(11. * z))
                                    .text_color(tone.fg)
                                    .whitespace_nowrap()
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .child(node.subtitle.clone()),
                            ),
                    ),
            )
            .child(div().pt(px(0.)).children(node.lines.iter().map(|line| {
                let color = match line.tone {
                    LineTone::Strong => theme.text,
                    LineTone::Plain => theme.text_muted,
                    LineTone::Muted => theme.text_faint,
                };
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8. * z))
                    .h(px(22. * z))
                    .px(px(12. * z))
                    .child(
                        div()
                            .min_w(px(0.))
                            .text_size(px(12.5 * z))
                            .text_color(color)
                            .when(line.tone == LineTone::Strong, |el| el.font_weight(FontWeight::MEDIUM))
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(line.text.clone()),
                    )
                    .child(
                        div()
                            .flex_none()
                            .font_family(detail_font)
                            .text_size(px(11. * z))
                            .text_color(theme.text_faint)
                            .whitespace_nowrap()
                            .child(line.detail.clone()),
                    )
            })))
    }

    fn canvas_mouse_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if event.pressed_button != Some(MouseButton::Left) {
            self.canvas.drag = None;
            return;
        }
        let zoom = self.canvas.zoom;
        match &mut self.canvas.drag {
            Some(Drag::Pan { from, start }) => {
                let delta = event.position - *from;
                self.canvas.pan = point(start.x + f32::from(delta.x), start.y + f32::from(delta.y));
                cx.notify();
            }
            Some(Drag::Node { id, from, start, moved }) => {
                let delta = event.position - *from;
                let (x, y) = (start.0 + f32::from(delta.x) / zoom, start.1 + f32::from(delta.y) / zoom);
                *moved = true;
                let id = id.clone();
                self.ws.move_node(&id, x, y);
                cx.notify();
            }
            None => {}
        }
    }

    fn canvas_mouse_up(&mut self, _: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(Drag::Node { moved: true, .. }) = self.canvas.drag.take()
            && let Err(error) = self.ws.save_layout()
        {
            self.set_status(format!("The layout could not be saved: {error:#}"), true, cx);
        }
    }

    fn overview_toolbar(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let zoom = self.canvas.zoom;
        let has_layout = !self.ws.positions.is_empty();
        div()
            .absolute()
            .top(rems(0.75))
            .right(rems(0.75))
            .flex()
            .items_center()
            .gap(rems(0.2))
            .p(rems(0.25))
            .rounded(px(10.))
            .bg(theme.surface)
            .border_1()
            .border_color(theme.border)
            .shadow_sm()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(icon_button("zoom-out", "minus", "Zoom out").on_click(cx.listener(|view, _, _, cx| {
                let center = view.canvas.center();
                view.canvas.zoom_at(1. / 1.2, center);
                cx.notify();
            })))
            .child(
                div()
                    .w(rems(3.2))
                    .text_center()
                    .text_size(rems(crate::theme::size::SMALL))
                    .text_color(theme.text_muted)
                    .child(format!("{}%", (zoom * 100.).round())),
            )
            .child(icon_button("zoom-in", "plus", "Zoom in").on_click(cx.listener(|view, _, _, cx| {
                let center = view.canvas.center();
                view.canvas.zoom_at(1.2, center);
                cx.notify();
            })))
            .child(icon_button("fit", "squares", "Fit to the window").on_click(cx.listener(|view, _, _, cx| {
                let graph = view.ws.graph.clone();
                view.canvas.fit(&graph);
                cx.notify();
            })))
            .child(icon_button("reset-layout", "refresh", "Arrange the cards again").disabled(!has_layout).on_click(cx.listener(
                |view, _, _, cx| {
                    match view.ws.reset_layout() {
                        Ok(()) => {
                            let graph = view.ws.graph.clone();
                            view.canvas.fit(&graph);
                        }
                        Err(error) => view.set_status(format!("{error:#}"), true, cx),
                    }
                    cx.notify();
                },
            )))
    }

    fn detail_panel(&self, id: &str, theme: &Theme, _: &mut Window, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let node = self.ws.graph.node(id)?.clone();
        let tone = kind_tone(node.kind, theme);
        let connections: Vec<(String, String)> = self
            .ws
            .graph
            .edges
            .iter()
            .filter_map(|edge| {
                let (other, outgoing) = if edge.from == node.id {
                    (&edge.to, true)
                } else if edge.to == node.id {
                    (&edge.from, false)
                } else {
                    return None;
                };
                let other = self.ws.graph.node(other)?;
                let what = match (edge.kind, outgoing) {
                    (EdgeKind::Serves, true) => format!("serves {}", other.title),
                    (EdgeKind::Serves, false) => format!("served by {}", other.title),
                    (EdgeKind::Relation, true) => format!("{} belongs to {}", edge.label, other.title),
                    (EdgeKind::Relation, false) => format!("{} of {}", other.title, edge.label),
                    (EdgeKind::Touches, true) => format!("{} {}", edge.label, other.title),
                    (EdgeKind::Touches, false) => format!("{} by {}", edge.label, other.title),
                    (EdgeKind::Event, true) => format!("{} starts {}", edge.label, other.title),
                    (EdgeKind::Event, false) => format!("started when {} is {}", other.title, edge.label),
                    (EdgeKind::Calls, true) => format!("calls {}", other.title),
                    (EdgeKind::Calls, false) => format!("called by {}", other.title),
                };
                Some((other.id.clone(), what))
            })
            .collect();
        let location = self.ws.locate(&node.id);
        Some(
            div()
                .id("detail")
                .role(Role::Group)
                .aria_label(SharedString::from(format!("Details of {}", node.title)))
                .absolute()
                .top(rems(4.))
                .right(rems(0.75))
                .bottom(rems(0.75))
                .w(rems(20.))
                .flex()
                .flex_col()
                .rounded(px(12.))
                .bg(theme.surface)
                .border_1()
                .border_color(theme.border)
                .shadow_lg()
                .overflow_hidden()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_scroll(|_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(rems(0.5))
                        .px(rems(1.))
                        .py(rems(0.75))
                        .bg(tone.bg)
                        .child(
                            div().flex().items_center().gap(rems(0.5)).min_w(px(0.)).child(icon(kind_icon(node.kind), 1.2, tone.fg)).child(
                                div().flex().flex_col().min_w(px(0.)).child(ui::heading(node.title.clone(), 2, cx)).child(
                                    div().text_size(rems(crate::theme::size::SMALL)).text_color(tone.fg).child(format!(
                                        "{} · {}",
                                        kind_name(node.kind),
                                        node.subtitle
                                    )),
                                ),
                            ),
                        )
                        .child(icon_button("close-detail", "close", "Close the details").on_click(cx.listener(|view, _, _, cx| {
                            view.canvas.selected = None;
                            cx.notify();
                        }))),
                )
                .child(
                    div()
                        .id("detail-body")
                        .flex_1()
                        .overflow_y_scroll()
                        .flex()
                        .flex_col()
                        .gap(rems(1.))
                        .p(rems(1.))
                        .child(div().flex().flex_col().gap(rems(0.3)).children(node.lines.iter().map(|line| {
                            div()
                                .flex()
                                .justify_between()
                                .gap(rems(0.75))
                                .text_size(rems(crate::theme::size::BODY))
                                .child(div().text_color(theme.text).child(line.text.clone()))
                                .child(
                                    div()
                                        .font_family(crate::assets::CODE_FONT)
                                        .text_size(rems(crate::theme::size::SMALL))
                                        .text_color(theme.text_faint)
                                        .child(line.detail.clone()),
                                )
                        })))
                        .when(!connections.is_empty(), |el| {
                            el.child(ui::label("Connections", cx)).child(div().flex().flex_col().gap(rems(0.15)).children(
                                connections.into_iter().enumerate().map(|(index, (other, what))| {
                                    let target = other.clone();
                                    div()
                                        .id(SharedString::from(format!("connection-{index}")))
                                        .role(Role::Button)
                                        .aria_label(SharedString::from(what.clone()))
                                        .focusable()
                                        .tab_stop(true)
                                        .flex()
                                        .items_center()
                                        .gap(rems(0.4))
                                        .px(rems(0.5))
                                        .py(rems(0.3))
                                        .rounded(px(6.))
                                        .text_size(rems(crate::theme::size::BODY))
                                        .text_color(theme.text_muted)
                                        .cursor_pointer()
                                        .hover(|s| s.bg(theme.hover))
                                        .child(icon("chevron-right", 0.85, theme.text_faint))
                                        .child(what)
                                        .on_click(cx.listener(move |view, _, _, cx| {
                                            view.canvas.selected = Some(target.clone());
                                            cx.notify();
                                        }))
                                }),
                            ))
                        }),
                )
                .when_some(location, |el, (file, line)| {
                    el.child(
                        div().p(rems(0.75)).border_t_1().border_color(theme.border).child(
                            ui::button("edit-node", "Edit in the specification")
                                .icon("external")
                                .description(format!("{}, line {}", codabra_config::portable(&file), line + 1))
                                .on_click(cx.listener(move |view, _, window, cx| view.open_file(file.clone(), Some(line), window, cx))),
                        ),
                    )
                }),
        )
    }
}

/// What the curves mean.
fn legend(theme: &Theme, cx: &mut Context<ProjectView>) -> impl IntoElement + use<> {
    let _ = cx;
    div()
        .absolute()
        .left(rems(0.75))
        .bottom(rems(0.75))
        .flex()
        .flex_col()
        .gap(rems(0.25))
        .px(rems(0.75))
        .py(rems(0.5))
        .rounded(px(10.))
        .bg(theme.surface)
        .border_1()
        .border_color(theme.border)
        .text_size(rems(crate::theme::size::SMALL))
        .text_color(theme.text_muted)
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .children([EdgeKind::Serves, EdgeKind::Relation, EdgeKind::Touches, EdgeKind::Event].into_iter().map(|kind| {
            div()
                .flex()
                .items_center()
                .gap(rems(0.5))
                .child(div().w(rems(1.4)).h(px(2.)).rounded(px(1.)).bg(edge_color(kind, theme)))
                .child(edge_name(kind))
        }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zooms_around_a_point() {
        let mut canvas = Canvas::new();
        canvas.pan = point(100., 50.);
        let at = point(300., 200.);
        let before = point((at.x - canvas.pan.x) / canvas.zoom, (at.y - canvas.pan.y) / canvas.zoom);
        canvas.zoom_at(1.5, at);
        let after = point((at.x - canvas.pan.x) / canvas.zoom, (at.y - canvas.pan.y) / canvas.zoom);
        assert!((before.x - after.x).abs() < 0.01 && (before.y - after.y).abs() < 0.01);
        canvas.zoom_at(100., at);
        assert_eq!(canvas.zoom, MAX_ZOOM);
    }
}
