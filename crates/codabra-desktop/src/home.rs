//! The first screen: recent projects, opening one, and creating one.

use std::collections::BTreeSet;
use std::path::PathBuf;

use gpui::{
    Context, Entity, EventEmitter, Focusable, FontWeight, PathPromptOptions, Role, SharedString, Window, div, prelude::*, px, rems,
};

use crate::input::{self, TextField};
use crate::recent;
use crate::theme::size;
use crate::ui::{self, button, chip, icon, icon_button};

/// Emitted to open the project in a directory; the notes say what was done to it.
pub struct Open(pub PathBuf, pub Vec<String>);

struct PackChoice {
    name: String,
    title: String,
    description: String,
}

pub struct Home {
    recent: Vec<PathBuf>,
    name: Entity<TextField>,
    location: Entity<TextField>,
    packs: Vec<PackChoice>,
    chosen: BTreeSet<String>,
    features: BTreeSet<String>,
    error: Option<String>,
    busy: bool,
}

impl EventEmitter<Open> for Home {}

/// Where new projects go by default: next to the latest one, or in the home directory.
fn default_location(recent: &[PathBuf]) -> PathBuf {
    recent
        .first()
        .and_then(|root| root.parent().map(PathBuf::from))
        .or_else(|| std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("."))
}

impl Home {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Home {
        let recent = recent::list();
        let location = default_location(&recent).display().to_string();
        let name = cx.new(|cx| TextField::new("Project name", "my-app", cx));
        let location = cx.new(|cx| TextField::new("Location", "/path/to/projects", cx).with_icon("folder").with_text(location));
        cx.subscribe_in(&name, window, |home: &mut Home, _, _: &input::Submitted, window, cx| home.create(window, cx)).detach();
        cx.subscribe(&name, |home: &mut Home, _, _: &input::Changed, cx| {
            home.error = None;
            cx.notify();
        })
        .detach();
        let packs: Vec<PackChoice> = codabra_engine::Pack::names(std::path::Path::new("."))
            .into_iter()
            .filter_map(|name| codabra_engine::Pack::find(std::path::Path::new("."), &name).ok())
            .map(|pack| PackChoice {
                name: pack.manifest.pack.name.clone(),
                title: pack.manifest.pack.title.clone(),
                description: pack.manifest.pack.description.clone(),
            })
            .collect();
        let chosen = packs.first().map(|pack| pack.name.clone()).into_iter().collect();
        Home { recent, name, location, packs, chosen, features: BTreeSet::new(), error: None, busy: false }
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.recent = recent::list();
        cx.notify();
    }

    pub fn set_error(&mut self, error: impl Into<String>, cx: &mut Context<Self>) {
        self.error = Some(error.into());
        cx.notify();
    }

    pub fn focus_name(&self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.name.read(cx).focus_handle(cx), cx);
    }

    /// Asks for a directory, then opens it.
    pub fn choose_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let paths =
            cx.prompt_for_paths(PathPromptOptions { files: false, directories: true, multiple: false, prompt: Some("Open".into()) });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = paths.await
                && let Some(path) = paths.into_iter().next()
            {
                let _ = this.update(cx, |_, cx| cx.emit(Open(path, Vec::new())));
            }
        })
        .detach();
    }

    fn choose_location(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let paths =
            cx.prompt_for_paths(PathPromptOptions { files: false, directories: true, multiple: false, prompt: Some("Choose".into()) });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = paths.await
                && let Some(path) = paths.into_iter().next()
            {
                let _ = this.update(cx, |home, cx| home.location.update(cx, |field, cx| field.set_text(path.display().to_string(), cx)));
            }
        })
        .detach();
    }

    fn create(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let name = self.name.read(cx).content.trim().to_owned();
        let location = PathBuf::from(self.location.read(cx).content.trim());
        if name.is_empty() {
            return self.set_error("Give the project a name.", cx);
        }
        if name.contains(['/', '\\']) || name.starts_with('.') {
            return self.set_error("The name becomes a directory: leave out slashes and leading dots.", cx);
        }
        if !location.is_dir() {
            return self.set_error(format!("{} is not a directory.", location.display()), cx);
        }
        if self.chosen.is_empty() {
            return self.set_error("Choose at least one target.", cx);
        }
        let dir = location.join(&name);
        let packs: Vec<String> = self.packs.iter().filter(|pack| self.chosen.contains(&pack.name)).map(|pack| pack.name.clone()).collect();
        let features: Vec<String> = self.features.iter().cloned().collect();
        self.busy = true;
        cx.notify();
        let created = codabra_cli::scaffold::create_with(&dir, &packs, &features);
        self.busy = false;
        match created {
            Ok(targets) => {
                let mut workspace = crate::workspace::Workspace::load(&dir);
                let note = match workspace.generate(&[], false) {
                    Ok(generated) => format!("Created {name} with {}. {}", targets.join(", "), generated.summary()),
                    Err(error) => format!("Created {name}, but it could not be generated: {error:#}"),
                };
                self.name.update(cx, |field, cx| field.set_text("", cx));
                cx.emit(Open(dir, vec![note]));
            }
            Err(error) => self.set_error(format!("{error:#}"), cx),
        }
    }

    fn recent_list(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = ui::theme(cx).clone();
        let body = if self.recent.is_empty() {
            div().child(ui::muted("Projects you open or create appear here.", cx)).into_any_element()
        } else {
            div()
                .id("recent")
                .role(Role::List)
                .aria_label("Recent projects")
                .flex()
                .flex_col()
                .gap(px(2.))
                .children(self.recent.iter().enumerate().map(|(index, root)| {
                    let open = root.clone();
                    let forget = root.clone();
                    let name = root.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
                    div()
                        .id(("recent", index))
                        .role(Role::ListItem)
                        .aria_label(SharedString::from(format!("{name}, {}", recent::display(root))))
                        .focusable()
                        .tab_stop(true)
                        .group("recent-row")
                        .flex()
                        .items_center()
                        .gap(rems(0.75))
                        .px(rems(0.75))
                        .py(rems(0.55))
                        .rounded(px(8.))
                        .cursor_pointer()
                        .hover(|s| s.bg(theme.hover))
                        .focus_visible(|s| s.bg(theme.hover))
                        .child(icon("folder", 1.15, theme.accent_text))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w(px(0.))
                                .child(div().text_color(theme.text).font_weight(FontWeight::MEDIUM).child(name))
                                .child(ui::small(recent::display(root), cx)),
                        )
                        .child(icon_button(("forget", index), "close", "Remove from the list").on_click(cx.listener(
                            move |home, _, _, cx| {
                                cx.stop_propagation();
                                recent::forget(&forget);
                                home.refresh(cx);
                            },
                        )))
                        .on_click(cx.listener(move |_, _, _, cx| cx.emit(Open(open.clone(), Vec::new()))))
                }))
                .into_any_element()
        };
        ui::card(cx)
            .flex_1()
            .min_w(rems(20.))
            .child(
                div().flex().items_center().justify_between().child(ui::heading("Recent projects", 2, cx)).child(
                    button("open", "Open a project")
                        .icon("folder")
                        .on_click(cx.listener(|home, _, window, cx| home.choose_project(window, cx))),
                ),
            )
            .child(body)
    }

    fn new_project(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = ui::theme(cx).clone();
        let packs = div().flex().flex_wrap().gap(rems(0.4)).children(self.packs.iter().map(|pack| {
            let name = pack.name.clone();
            chip(
                SharedString::from(format!("pack-{}", pack.name)),
                self.chosen.contains(&pack.name),
                pack.title.clone(),
                cx.listener(move |home, _, _, cx| {
                    if !home.chosen.remove(&name) {
                        home.chosen.insert(name.clone());
                    }
                    home.error = None;
                    cx.notify();
                }),
                cx,
            )
            .tooltip(ui::tip(pack.description.clone()))
        }));
        let features = div().flex().flex_wrap().gap(rems(0.4)).children(["admin", "comments"].into_iter().map(|feature| {
            chip(
                SharedString::from(format!("feature-{feature}")),
                self.features.contains(feature),
                feature,
                cx.listener(move |home, _, _, cx| {
                    if !home.features.remove(feature) {
                        home.features.insert(feature.to_owned());
                    }
                    cx.notify();
                }),
                cx,
            )
        }));
        ui::card(cx)
            .w(rems(30.))
            .flex_none()
            .child(ui::heading("New project", 2, cx))
            .child(ui::muted("A starter specification with accounts and tasks, generated for the targets you choose.", cx))
            .child(div().flex().flex_col().gap(rems(0.3)).child(ui::label("Name", cx)).child(self.name.clone()))
            .child(div().flex().flex_col().gap(rems(0.3)).child(ui::label("Location", cx)).child(
                div().flex().gap(rems(0.4)).child(div().flex_1().min_w(px(0.)).child(self.location.clone())).child(
                    button("choose-location", "Choose").on_click(cx.listener(|home, _, window, cx| home.choose_location(window, cx))),
                ),
            ))
            .child(div().flex().flex_col().gap(rems(0.3)).child(ui::label("Targets", cx)).child(packs))
            .child(div().flex().flex_col().gap(rems(0.3)).child(ui::label("Features (accounts are always on)", cx)).child(features))
            .children(self.error.clone().map(|error| {
                div()
                    .id("create-error")
                    .role(Role::Alert)
                    .flex()
                    .gap(rems(0.5))
                    .p(rems(0.6))
                    .rounded(px(8.))
                    .bg(theme.danger.bg)
                    .text_color(theme.danger.fg)
                    .text_size(rems(size::BODY))
                    .child(icon("alert", 1., theme.danger.fg))
                    .child(error)
            }))
            .child(
                div().flex().justify_end().child(
                    button("create", if self.busy { "Creating…" } else { "Create the project" })
                        .primary()
                        .icon("folder-plus")
                        .disabled(self.busy)
                        .on_click(cx.listener(|home, _, window, cx| home.create(window, cx))),
                ),
            )
    }
}

impl Render for Home {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = ui::theme(cx).clone();
        div().id("home").size_full().overflow_y_scroll().child(
            div()
                .flex()
                .flex_col()
                .gap(rems(1.5))
                .max_w(rems(72.))
                .mx_auto()
                .p(rems(2.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(rems(0.9))
                        .child(div().flex().items_center().justify_center().size(rems(3.)).rounded(px(12.)).bg(theme.accent).child(icon(
                            "squares",
                            1.6,
                            theme.on_accent,
                        )))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .child(ui::heading("Codabra", 1, cx))
                                .child(ui::muted("Describe an application once, generate it in the language you choose.", cx)),
                        )
                        .child(div().flex_1())
                        .child(ui::small(format!("version {}", env!("CARGO_PKG_VERSION")), cx)),
                )
                .child(div().flex().flex_wrap().items_start().gap(rems(1.25)).child(self.recent_list(cx)).child(self.new_project(cx))),
        )
    }
}
