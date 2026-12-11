//! An open project: the overview, the files of the specification with their problems, and the
//! targets with their commands.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

use codabra_compiler::Diagnostic;
use gpui::{
    Context, Entity, EventEmitter, FocusHandle, Focusable, FontWeight, Role, ScrollHandle, SharedString, Subscription, Task, Window, div,
    prelude::*, px, rems,
};

use crate::editor::{self, Editor, Mark};
use crate::input::{self, TextField};
use crate::overview::Canvas;
use crate::runner::{Run, State};
use crate::theme::{Theme, size};
use crate::ui::{self, badge, button, icon, icon_button, tab};
use crate::workspace::{Generated, Workspace};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Overview,
    Files,
    Targets,
}

/// Emitted to go back to the list of projects.
pub struct Close;

struct Buffer {
    editor: Entity<Editor>,
    /// The text as on disk.
    saved: String,
    _subscriptions: Vec<Subscription>,
}

struct Status {
    text: String,
    error: bool,
    /// Files that stop a generation: offered to overwrite.
    conflicts: Vec<String>,
}

pub struct ProjectView {
    pub ws: Workspace,
    pub tab: Tab,
    pub canvas: Canvas,
    current: Option<PathBuf>,
    buffers: BTreeMap<PathBuf, Buffer>,
    new_file: Entity<TextField>,
    check: Option<Task<()>>,
    run: Option<Run>,
    log_scroll: ScrollHandle,
    log_lines: usize,
    status: Option<Status>,
    /// Where focus goes back when the focused element disappears.
    root_focus: FocusHandle,
    _poll: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<Close> for ProjectView {}

impl ProjectView {
    pub fn new(ws: Workspace, notes: Vec<String>, root_focus: FocusHandle, window: &mut Window, cx: &mut Context<Self>) -> ProjectView {
        let new_file = cx.new(|cx| TextField::new("New file name", "orders.yml", cx).with_icon("plus"));
        let subscription = cx.subscribe_in(&new_file, window, |view: &mut ProjectView, _, _: &input::Submitted, window, cx| {
            view.create_file(window, cx);
        });
        let poll = cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(500)).await;
                if this.update_in(cx, |view, window, cx| view.poll(window, cx)).is_err() {
                    break;
                }
            }
        });
        let mut view = ProjectView {
            tab: if ws.graph.nodes.is_empty() && ws.compilation.has_errors() { Tab::Files } else { Tab::Overview },
            ws,
            canvas: Canvas::new(),
            current: None,
            buffers: BTreeMap::new(),
            new_file,
            check: None,
            run: None,
            log_scroll: ScrollHandle::new(),
            log_lines: 0,
            status: None,
            root_focus,
            _poll: poll,
            _subscriptions: vec![subscription],
        };
        if !notes.is_empty() {
            view.status = Some(Status { text: notes.join("\n"), error: false, conflicts: Vec::new() });
        }
        view
    }

    pub fn set_status(&mut self, text: impl Into<String>, error: bool, cx: &mut Context<Self>) {
        self.status = Some(Status { text: text.into(), error, conflicts: Vec::new() });
        cx.notify();
    }

    /// Files with changes not saved yet.
    fn unsaved(&self, cx: &Context<Self>) -> Vec<(PathBuf, String)> {
        self.buffers
            .iter()
            .filter_map(|(file, buffer)| {
                let text = buffer.editor.read(cx).text();
                (text != buffer.saved).then(|| (file.clone(), text.to_owned()))
            })
            .collect()
    }

    fn poll(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(run) = self.run.as_mut() {
            let finished = run.poll();
            let lines = run.line_count();
            if finished || lines != self.log_lines {
                self.log_lines = lines;
                self.log_scroll.scroll_to_bottom();
                cx.notify();
            }
        }
        if !self.ws.changed_on_disk() {
            return;
        }
        self.ws.reload();
        // Files changed elsewhere: show them, unless they have changes of their own here.
        for (file, buffer) in &mut self.buffers {
            let Ok(text) = std::fs::read_to_string(self.ws.root.join(file)) else { continue };
            let unchanged = buffer.editor.read(cx).text() == buffer.saved;
            if unchanged && text != buffer.saved {
                buffer.editor.update(cx, |editor, cx| {
                    editor.load(text.clone());
                    cx.notify();
                });
            }
            buffer.saved = text;
        }
        self.buffers.retain(|file, _| self.ws.files.contains(file));
        if self.current.as_ref().is_some_and(|file| !self.ws.files.contains(file)) {
            self.current = None;
        }
        self.recheck(cx);
        let _ = window;
        cx.notify();
    }

    /// Compiles again with the unsaved text, so problems and the overview follow typing.
    fn recheck(&mut self, cx: &mut Context<Self>) {
        let unsaved = self.unsaved(cx);
        if !unsaved.is_empty() {
            let compilation = self.ws.check(&unsaved);
            self.ws.set_compilation(compilation);
        }
        self.update_marks(cx);
    }

    fn schedule_check(&mut self, cx: &mut Context<Self>) {
        self.check = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(350)).await;
            let _ = this.update(cx, |view, cx| {
                if view.unsaved(cx).is_empty() {
                    view.ws.reload();
                    view.update_marks(cx);
                } else {
                    view.recheck(cx);
                }
                cx.notify();
            });
        }));
    }

    fn update_marks(&mut self, cx: &mut Context<Self>) {
        for (file, buffer) in &self.buffers {
            let marks: Vec<Mark> = self
                .ws
                .compilation
                .diagnostics
                .iter()
                .filter(|diagnostic| &diagnostic.file == file)
                .filter_map(|diagnostic| {
                    Some(Mark {
                        line: diagnostic.line?.saturating_sub(1),
                        error: diagnostic.is_error(),
                        message: diagnostic.message.clone(),
                    })
                })
                .collect();
            buffer.editor.update(cx, |editor, cx| editor.set_marks(marks, cx));
        }
    }

    /// Shows `file` in the editor, at `line` (from 0) when given.
    pub fn open_file(&mut self, file: PathBuf, line: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        if !self.buffers.contains_key(&file) {
            let text = match std::fs::read_to_string(self.ws.root.join(&file)) {
                Ok(text) => text,
                Err(error) => {
                    self.set_status(format!("{} cannot be read: {error}", file.display()), true, cx);
                    return;
                }
            };
            let editor = cx.new(|cx| Editor::new(text.clone(), cx));
            let changed = cx.subscribe(&editor, |view: &mut ProjectView, _, _: &editor::Changed, cx| {
                view.schedule_check(cx);
                cx.notify();
            });
            let save = cx.subscribe(&editor, |view: &mut ProjectView, _, _: &editor::SaveRequested, cx| view.save_current(cx));
            // The problem of the cursor's line is shown under the editor.
            let moved = cx.observe(&editor, |_, _, cx| cx.notify());
            self.buffers.insert(file.clone(), Buffer { editor, saved: text, _subscriptions: vec![changed, save, moved] });
            self.update_marks(cx);
        }
        self.current = Some(file.clone());
        self.tab = Tab::Files;
        if let Some(buffer) = self.buffers.get(&file) {
            let editor = buffer.editor.clone();
            match line {
                Some(line) => editor.update(cx, |editor, cx| editor.go_to_line(line, window, cx)),
                None => window.focus(&editor.read(cx).focus_handle(cx), cx),
            }
        }
        cx.notify();
    }

    fn save_current(&mut self, cx: &mut Context<Self>) {
        let Some(file) = self.current.clone() else { return };
        self.save(&[file], cx);
    }

    /// Saves `files`, or every file with changes when empty.
    fn save(&mut self, files: &[PathBuf], cx: &mut Context<Self>) -> bool {
        let unsaved: Vec<(PathBuf, String)> =
            self.unsaved(cx).into_iter().filter(|(file, _)| files.is_empty() || files.contains(file)).collect();
        for (file, text) in &unsaved {
            if let Err(error) = self.ws.save(file, text) {
                self.set_status(format!("{error:#}"), true, cx);
                return false;
            }
            if let Some(buffer) = self.buffers.get_mut(file) {
                buffer.saved = text.clone();
            }
        }
        if !unsaved.is_empty() {
            self.recheck(cx);
            let names: Vec<String> = unsaved.iter().map(|(file, _)| codabra_config::portable(file)).collect();
            let (errors, _) = self.ws.counts();
            let note = if errors > 0 {
                format!(" The project has {errors} problem{}.", if errors == 1 { "" } else { "s" })
            } else {
                String::new()
            };
            self.set_status(format!("Saved {}.{note}", names.join(", ")), false, cx);
        }
        true
    }

    /// Saves everything when the window closes, so that nothing typed is lost.
    pub fn save_all(&mut self, cx: &mut Context<Self>) {
        self.save(&[], cx);
    }

    fn create_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.new_file.read(cx).content.clone();
        match self.ws.new_file(&name) {
            Ok(file) => {
                self.new_file.update(cx, |field, cx| field.set_text("", cx));
                self.open_file(file.clone(), None, window, cx);
                self.set_status(format!("Created {}.", codabra_config::portable(&file)), false, cx);
            }
            Err(error) => self.set_status(format!("{error:#}"), true, cx),
        }
    }

    fn generate(&mut self, only: Vec<String>, force: bool, cx: &mut Context<Self>) {
        if !self.save(&[], cx) {
            return;
        }
        match self.ws.generate(&only, force) {
            Ok(Generated::Conflicts(files)) => {
                self.status = Some(Status {
                    text: "These files changed since Codabra wrote them. Overwrite them, or move your changes elsewhere first.".into(),
                    error: true,
                    conflicts: files,
                });
            }
            Ok(done) => {
                let mut text = done.summary();
                if let Generated::Done { kept, .. } = &done
                    && !kept.is_empty()
                {
                    text.push_str(&format!(" Kept, because they were edited: {}.", kept.join(", ")));
                }
                self.set_status(text, false, cx);
            }
            Err(error) => self.set_status(format!("{error:#}"), true, cx),
        }
        self.update_marks(cx);
        cx.notify();
    }

    fn start(&mut self, title: String, args: Vec<String>, cx: &mut Context<Self>) {
        if !self.save(&[], cx) {
            return;
        }
        if let Some(mut run) = self.run.take() {
            run.stop();
        }
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        match Run::start(title, &self.ws.root, &args) {
            Ok(run) => {
                self.run = Some(run);
                self.log_lines = 0;
                self.tab = Tab::Targets;
            }
            Err(error) => self.set_status(format!("{error:#}"), true, cx),
        }
        cx.notify();
    }

    fn diagnostics_badge(&self, theme: &Theme) -> impl IntoElement + use<> {
        let (errors, warnings) = self.ws.counts();
        if let Some(error) = &self.ws.error {
            return badge(theme.danger, "alert", "Cannot be read").id("state").tooltip(ui::tip(error.clone()));
        }
        if errors > 0 {
            badge(theme.danger, "alert", format!("{errors} problem{}", if errors == 1 { "" } else { "s" }))
                .id("state")
                .tooltip(ui::tip("See Files"))
        } else if warnings > 0 {
            badge(theme.warning, "info", format!("{warnings} warning{}", if warnings == 1 { "" } else { "s" }))
                .id("state")
                .tooltip(ui::tip("See Files"))
        } else {
            badge(theme.success, "check", "Valid").id("state").tooltip(ui::tip("The specification has no problem"))
        }
    }

    fn header(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let unsaved = self.unsaved(cx).len();
        let has_targets = !self.ws.targets.is_empty();
        div()
            .flex()
            .flex_col()
            .bg(theme.surface_alt)
            .border_b_1()
            .border_color(theme.border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(rems(0.75))
                    .px(rems(1.))
                    .pt(rems(0.75))
                    .pb(rems(0.4))
                    .child(icon_button("back", "chevron-left", "All projects").on_click(cx.listener(|view, _, _, cx| {
                        view.save_all(cx);
                        cx.emit(Close);
                    })))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w(px(0.))
                            .flex_1()
                            .child(ui::heading(self.ws.name.clone(), 1, cx))
                            .child(ui::small(crate::recent::display(&self.ws.root), cx)),
                    )
                    .child(self.diagnostics_badge(theme))
                    .when(unsaved > 0, |el| {
                        el.child(
                            button("save-all", "Save")
                                .icon("check")
                                .description(format!("{unsaved} file{} not saved", if unsaved == 1 { "" } else { "s" }))
                                .on_click(cx.listener(|view, _, _, cx| {
                                    view.save(&[], cx);
                                })),
                        )
                    })
                    .child(
                        button("generate", "Generate")
                            .primary()
                            .icon("bolt")
                            .disabled(!has_targets || self.ws.compilation.has_errors())
                            .description(if has_targets {
                                "Write the code of every target, and remove the files no longer generated"
                            } else {
                                "Add a target first"
                            })
                            .on_click(cx.listener(|view, _, _, cx| view.generate(Vec::new(), false, cx))),
                    ),
            )
            .child(
                div()
                    .id("tabs")
                    .role(Role::TabList)
                    .aria_label("Project")
                    .flex()
                    .gap(rems(0.25))
                    .px(rems(1.))
                    .child(tab(
                        "tab-overview",
                        self.tab == Tab::Overview,
                        "Overview",
                        cx.listener(|view, _, window, cx| view.show(Tab::Overview, window, cx)),
                        cx,
                    ))
                    .child(tab(
                        "tab-files",
                        self.tab == Tab::Files,
                        "Files",
                        cx.listener(|view, _, window, cx| view.show(Tab::Files, window, cx)),
                        cx,
                    ))
                    .child(tab(
                        "tab-targets",
                        self.tab == Tab::Targets,
                        "Targets",
                        cx.listener(|view, _, window, cx| view.show(Tab::Targets, window, cx)),
                        cx,
                    )),
            )
    }

    /// Shows `tab`. Leaving Files hides the editor, which may have the focus: the window takes
    /// it back, so that shortcuts keep working.
    pub fn show(&mut self, tab: Tab, window: &mut Window, cx: &mut Context<Self>) {
        if tab != Tab::Files {
            window.focus(&self.root_focus, cx);
        }
        self.tab = tab;
        cx.notify();
    }

    fn status_bar(&self, theme: &Theme, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let status = self.status.as_ref()?;
        let tone = if status.error { theme.danger } else { theme.success };
        let conflicts = status.conflicts.clone();
        Some(
            div()
                .id("status")
                .role(if status.error { Role::Alert } else { Role::Status })
                .flex()
                .items_start()
                .gap(rems(0.6))
                .px(rems(1.))
                .py(rems(0.6))
                .bg(tone.bg)
                .text_color(tone.fg)
                .text_size(rems(size::BODY))
                .border_b_1()
                .border_color(theme.border)
                .child(icon(if status.error { "alert" } else { "check" }, 1.05, tone.fg))
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap(rems(0.3))
                        .children(status.text.lines().map(|line| div().child(line.to_owned())))
                        .children(
                            conflicts
                                .iter()
                                .map(|file| div().font_family(crate::assets::CODE_FONT).text_size(rems(size::SMALL)).child(file.clone())),
                        )
                        .when(!conflicts.is_empty(), |el| {
                            el.child(div().pt(rems(0.3)).child(button("overwrite", "Overwrite these files").danger().on_click(
                                cx.listener(|view, _, _, cx| {
                                    view.status = None;
                                    view.generate(Vec::new(), true, cx);
                                }),
                            )))
                        }),
                )
                .child(icon_button("dismiss", "close", "Dismiss").on_click(cx.listener(|view, _, _, cx| {
                    view.status = None;
                    cx.notify();
                }))),
        )
    }

    fn render_files(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = ui::theme(cx).clone();
        if self.current.is_none()
            && let Some(first) = self.ws.files.get(1).or(self.ws.files.first()).cloned()
        {
            self.open_file(first, None, window, cx);
        }
        let unsaved: Vec<PathBuf> = self.unsaved(cx).into_iter().map(|(file, _)| file).collect();
        let diagnostics = self.ws.compilation.diagnostics.clone();
        let per_file = |file: &PathBuf| diagnostics.iter().filter(|d| &d.file == file && d.is_error()).count();
        let files = div().id("files").role(Role::List).aria_label("Specification files").flex().flex_col().gap(px(2.)).children(
            self.ws.files.iter().enumerate().map(|(index, file)| {
                let selected = self.current.as_ref() == Some(file);
                let errors = per_file(file);
                let dirty = unsaved.contains(file);
                let open = file.clone();
                let name = codabra_config::portable(file);
                div()
                    .id(("file", index))
                    .role(Role::ListItem)
                    .aria_label(SharedString::from(format!("{name}{}", if dirty { ", not saved" } else { "" })))
                    .aria_selected(selected)
                    .focusable()
                    .tab_stop(true)
                    .flex()
                    .items_center()
                    .gap(rems(0.45))
                    .px(rems(0.6))
                    .py(rems(0.35))
                    .rounded(px(7.))
                    .when(selected, |el| el.bg(theme.selection))
                    .when(!selected, |el| el.hover(|s| s.bg(theme.hover)))
                    .cursor_pointer()
                    .focus_visible(|s| s.border_1().border_color(theme.focus))
                    .text_size(rems(size::BODY))
                    .text_color(theme.text)
                    .child(icon(if index == 0 { "settings" } else { "layers" }, 0.95, theme.text_faint))
                    .child(div().flex_1().min_w(px(0.)).overflow_hidden().text_ellipsis().whitespace_nowrap().child(name))
                    .when(dirty, |el| {
                        el.child(div().id(("dirty", index)).size(px(8.)).rounded(px(4.)).bg(theme.accent).tooltip(ui::tip("Not saved")))
                    })
                    .when(errors > 0, |el| el.child(badge(theme.danger, "alert", errors.to_string())))
                    .on_click(cx.listener(move |view, _, window, cx| view.open_file(open.clone(), None, window, cx)))
            }),
        );
        let sidebar = div()
            .flex()
            .flex_col()
            .gap(rems(0.75))
            .w(rems(15.))
            .flex_none()
            .p(rems(0.75))
            .border_r_1()
            .border_color(theme.border)
            .bg(theme.surface_alt)
            .child(ui::label("Files", cx))
            .child(files)
            .child(div().flex().flex_col().gap(rems(0.4)).pt(rems(0.5)).child(self.new_file.clone()).child(
                button("new-file", "Add a file").icon("plus").on_click(cx.listener(|view, _, window, cx| view.create_file(window, cx))),
            ))
            .child(div().flex_1())
            .child(ui::small("Ctrl+S saves · Ctrl+Z undoes · Tab indents · Ctrl+/ comments", cx));

        let current = self.current.clone();
        let editor = current.as_ref().and_then(|file| self.buffers.get(file)).map(|buffer| buffer.editor.clone());
        let dirty = current.as_ref().is_some_and(|file| unsaved.contains(file));
        let main = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(0.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(rems(0.6))
                    .h(rems(2.6))
                    .px(rems(0.9))
                    .border_b_1()
                    .border_color(theme.border)
                    .bg(theme.surface)
                    .child(
                        div()
                            .flex_1()
                            .font_family(crate::assets::CODE_FONT)
                            .text_size(rems(size::SMALL))
                            .text_color(theme.text_muted)
                            .child(current.as_ref().map(|file| codabra_config::portable(file)).unwrap_or_default()),
                    )
                    .when(dirty, |el| el.child(ui::small("Not saved", cx)))
                    .child(
                        button("save", "Save").icon("check").disabled(!dirty).on_click(cx.listener(|view, _, _, cx| view.save_current(cx))),
                    ),
            )
            .child(div().flex_1().min_h(px(0.)).children(editor.clone()))
            .children(editor.and_then(|editor| editor.read(cx).mark_at_cursor().cloned()).map(|mark| {
                let tone = if mark.error { theme.danger } else { theme.warning };
                div()
                    .id("line-problem")
                    .role(Role::Status)
                    .flex()
                    .items_center()
                    .gap(rems(0.5))
                    .px(rems(0.9))
                    .py(rems(0.35))
                    .bg(tone.bg)
                    .text_color(tone.fg)
                    .text_size(rems(size::BODY))
                    .child(icon(if mark.error { "alert" } else { "info" }, 0.95, tone.fg))
                    .child(format!("Line {}: {}", mark.line + 1, mark.message))
            }))
            .child(problems(&diagnostics, &theme, cx));
        div().flex().flex_1().min_h(px(0.)).child(sidebar).child(main)
    }

    fn render_targets(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = ui::theme(cx).clone();
        let running = self.run.as_ref().is_some_and(|run| run.state == State::Running);
        let valid = !self.ws.compilation.has_errors();
        let used: Vec<&str> = self.ws.targets.iter().map(|target| target.pack.as_str()).collect();
        let packs: Vec<(String, String, String)> = codabra_engine::Pack::names(&self.ws.root)
            .into_iter()
            .filter(|name| !used.contains(&name.as_str()))
            .filter_map(|name| codabra_engine::Pack::find(&self.ws.root, &name).ok())
            .map(|pack| (pack.manifest.pack.name.clone(), pack.manifest.pack.title.clone(), pack.manifest.pack.description.clone()))
            .collect();
        let cards = self.ws.targets.iter().enumerate().map(|(index, target)| {
            let name = target.name.clone();
            let (dev, build, generate, open) = (name.clone(), name.clone(), name.clone(), target.port);
            ui::card(cx)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(rems(0.6))
                        .child(ui::heading(target.name.clone(), 2, cx))
                        .child(badge(theme.api, "layers", target.title.clone()))
                        .child(div().flex_1())
                        .child(ui::small(format!("port {} · {} · {}", target.port, target.database, target.output), cx)),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(rems(0.5))
                        .child(
                            button(("target-generate", index), "Generate")
                                .icon("bolt")
                                .disabled(!valid)
                                .on_click(cx.listener(move |view, _, _, cx| view.generate(vec![generate.clone()], false, cx))),
                        )
                        .child(
                            button(("target-dev", index), "Start")
                                .icon("play")
                                .primary()
                                .disabled(!valid)
                                .description("Generate, install the dependencies when they changed, and start the development server")
                                .on_click(cx.listener(move |view, _, _, cx| {
                                    view.start(format!("{dev}: development server"), vec!["dev".into(), "--target".into(), dev.clone()], cx)
                                })),
                        )
                        .child(
                            button(("target-build", index), "Build the image")
                                .icon("storage")
                                .disabled(!valid)
                                .description("Generate, then build the Docker image")
                                .on_click(cx.listener(move |view, _, _, cx| {
                                    view.start(format!("{build}: Docker image"), vec!["build".into(), "--target".into(), build.clone()], cx)
                                })),
                        )
                        .child(button(("target-open", index), "Open in the browser").icon("external").ghost().disabled(!running).on_click(
                            move |_, _, cx| {
                                cx.open_url(&format!("http://localhost:{open}"));
                            },
                        )),
                )
        });
        let add = ui::card(cx)
            .child(ui::heading("Add a target", 2, cx))
            .child(ui::muted("Generate the same application in another language or framework.", cx))
            .child(div().flex().flex_col().gap(rems(0.4)).children(packs.into_iter().map(|(name, title, description)| {
                let pack = name.clone();
                div()
                    .flex()
                    .items_center()
                    .gap(rems(0.75))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w(px(0.))
                            .child(div().text_color(theme.text).font_weight(FontWeight::MEDIUM).child(title))
                            .child(ui::small(description, cx)),
                    )
                    .child(button(SharedString::from(format!("add-{name}")), "Add").icon("plus").on_click(cx.listener(
                        move |view, _, _, cx| match view.ws.add_target(&pack) {
                            Ok(name) => view.generate(vec![name], false, cx),
                            Err(error) => view.set_status(format!("{error:#}"), true, cx),
                        },
                    )))
            })));
        let log = self.run.as_ref().map(|run| {
            let (tone, word) = match run.state {
                State::Running => (theme.api, "Running"),
                State::Finished(true) => (theme.success, "Finished"),
                State::Finished(false) => (theme.danger, "Stopped or failed"),
            };
            div()
                .flex()
                .flex_col()
                .h(rems(18.))
                .flex_none()
                .border_t_1()
                .border_color(theme.border)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(rems(0.6))
                        .px(rems(1.))
                        .py(rems(0.4))
                        .bg(theme.surface_alt)
                        .child(div().font_weight(FontWeight::SEMIBOLD).text_color(theme.text).child(run.title.clone()))
                        .child(badge(tone, if run.state == State::Running { "play" } else { "dot" }, word))
                        .child(div().flex_1())
                        .when(run.state == State::Running, |el| {
                            el.child(button("stop", "Stop").icon("close").danger().on_click(cx.listener(|view, _, _, cx| {
                                if let Some(run) = view.run.as_mut() {
                                    run.stop();
                                }
                                cx.notify();
                            })))
                        })
                        .when(run.state != State::Running, |el| {
                            el.child(icon_button("clear-log", "trash", "Close the log").on_click(cx.listener(|view, _, _, cx| {
                                view.run = None;
                                cx.notify();
                            })))
                        }),
                )
                .child(
                    div()
                        .id("log")
                        .role(Role::Log)
                        .aria_label("Output")
                        .flex_1()
                        .overflow_y_scroll()
                        .track_scroll(&self.log_scroll)
                        .px(rems(1.))
                        .py(rems(0.5))
                        .bg(theme.surface)
                        .font_family(crate::assets::CODE_FONT)
                        .text_size(px(12.5))
                        .text_color(theme.text)
                        .children(run.lines().into_iter().map(|line| div().whitespace_nowrap().child(line))),
                )
        });
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .child(
                div()
                    .id("targets")
                    .flex_1()
                    .overflow_y_scroll()
                    .p(rems(1.25))
                    .flex()
                    .flex_col()
                    .gap(rems(0.9))
                    .when(self.ws.targets.is_empty(), |el| {
                        el.child(ui::muted("No target yet: add one below to generate the application.", cx))
                    })
                    .children(cards)
                    .child(add),
            )
            .children(log)
    }
}

/// The problems of the project, each one opening its file at its line.
fn problems(diagnostics: &[Diagnostic], theme: &Theme, cx: &mut Context<ProjectView>) -> impl IntoElement + use<> {
    let count = diagnostics.len();
    div()
        .id("problems")
        .role(Role::List)
        .aria_label(SharedString::from(format!("{count} problems")))
        .flex()
        .flex_col()
        .max_h(rems(11.))
        .flex_none()
        .overflow_y_scroll()
        .border_t_1()
        .border_color(theme.border)
        .bg(theme.surface_alt)
        .when(count == 0, |el| {
            el.child(
                div()
                    .flex()
                    .items_center()
                    .gap(rems(0.5))
                    .px(rems(1.))
                    .py(rems(0.5))
                    .text_size(rems(size::BODY))
                    .text_color(theme.success.fg)
                    .child(icon("check", 1., theme.success.fg))
                    .child("No problem"),
            )
        })
        .children(diagnostics.iter().enumerate().map(|(index, diagnostic)| {
            let tone = if diagnostic.is_error() { theme.danger } else { theme.warning };
            let file = diagnostic.file.clone();
            let line = diagnostic.line.map(|line| line.saturating_sub(1));
            let place = match diagnostic.line {
                Some(line) => format!("{}:{line}", codabra_config::portable(&diagnostic.file)),
                None => codabra_config::portable(&diagnostic.file),
            };
            div()
                .id(("problem", index))
                .role(Role::ListItem)
                .aria_label(SharedString::from(format!("{place}: {}", diagnostic.message)))
                .focusable()
                .tab_stop(true)
                .flex()
                .items_start()
                .gap(rems(0.5))
                .px(rems(1.))
                .py(rems(0.4))
                .cursor_pointer()
                .hover(|s| s.bg(theme.hover))
                .focus_visible(|s| s.bg(theme.hover))
                .text_size(rems(size::BODY))
                .child(icon(if diagnostic.is_error() { "alert" } else { "info" }, 1., tone.fg))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(px(0.))
                        .child(
                            div()
                                .flex()
                                .gap(rems(0.5))
                                .child(
                                    div()
                                        .font_family(crate::assets::CODE_FONT)
                                        .text_size(rems(size::SMALL))
                                        .text_color(theme.text_muted)
                                        .child(place),
                                )
                                .when(!diagnostic.path.is_empty(), |el| el.child(ui::small(diagnostic.path.clone(), cx))),
                        )
                        .child(div().text_color(theme.text).child(diagnostic.message.clone()))
                        .children(diagnostic.help.clone().map(|help| div().text_color(theme.text_muted).child(format!("help: {help}")))),
                )
                .on_click(cx.listener(move |view, _, window, cx| view.open_file(file.clone(), line, window, cx)))
        }))
}

impl Render for ProjectView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = ui::theme(cx).clone();
        let body = match self.tab {
            Tab::Overview => self.render_overview(window, cx).into_any_element(),
            Tab::Files => self.render_files(window, cx).into_any_element(),
            Tab::Targets => self.render_targets(cx).into_any_element(),
        };
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(self.header(&theme, cx))
            .children(self.status_bar(&theme, cx))
            .child(div().id("body").role(Role::TabPanel).flex().flex_1().min_h(px(0.)).child(body))
    }
}
