pub mod commands;
pub mod completion;
pub mod export;
pub mod files;
pub mod jobs;
pub mod search;
pub mod session;
pub mod steps;
pub mod tools;

use crate::{
    command::{Action, Command},
    editor::{
        OpenDocument,
        input::EditorEvent,
        view::{EditorContext, EditorView},
    },
    settings::{self, Automation, Panel, Paths, ProjectNode, Settings, Step},
    shortcut::Shortcut,
    ui::{self, dialogs::Dialogs, theme::Theme},
};
use bytepad_core::document::{Document, DocumentId, Pane};
use bytepad_i18n::t;
use bytepad_syntax::{LanguageInfo, LanguageRegistry};
use eframe::egui::{self, Event, Rect, Ui, ViewportCommand};
use jobs::Jobs;
use std::{
    collections::{HashMap, VecDeque},
    path::PathBuf,
    time::{Duration, Instant},
};

pub struct PaneState {
    pub tabs: Vec<DocumentId>,
    pub active: usize,
    pub view: EditorView,
    pub reveal_tab: bool,
}

impl PaneState {
    fn new(pane: Pane) -> Self {
        Self {
            tabs: Vec::new(),
            active: 0,
            view: EditorView::new(pane),
            reveal_tab: true,
        }
    }

    pub fn current(&self) -> Option<DocumentId> {
        self.tabs.get(self.active).copied()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tone {
    Info,
    Success,
    Error,
}

pub struct Toast {
    pub text: String,
    pub tone: Tone,
    pub until: Instant,
}

#[derive(Default)]
pub struct Recorder {
    pub active: bool,
    pub steps: Vec<Step>,
}

#[derive(Default)]
pub struct Closing {
    pub queue: VecDeque<DocumentId>,
    pub exit: bool,
    pub asking: Option<DocumentId>,
}

pub const PLAIN_TEXT: &str = "text";

pub struct App {
    pub paths: Paths,
    pub settings: Settings,
    pub saved_settings: Settings,
    pub automation: Automation,
    pub registry: LanguageRegistry,
    pub theme: Theme,
    pub docs: HashMap<DocumentId, OpenDocument>,
    pub panes: [PaneState; 2],
    pub focused: Pane,
    pub recent: Vec<PathBuf>,
    pub folders: Vec<PathBuf>,
    pub projects: Vec<ProjectNode>,
    pub dialogs: Dialogs,
    pub panels: ui::panels::Panels,
    pub find: search::FindState,
    pub results: search::Results,
    pub completion: Option<completion::Popup>,
    pub hint: Option<completion::Hint>,
    pub recorder: Recorder,
    pub clipboard: VecDeque<String>,
    pub toasts: Vec<Toast>,
    pub closing: Closing,
    pub jobs: Jobs,
    pub overtype: bool,
    pub distraction_free: bool,
    pub shortcuts: HashMap<Shortcut, Command>,
    pub begin_select: Option<usize>,
    pub added_carets: Vec<bytepad_core::selection::Selections>,
    pub plugins: crate::plugins::Plugins,
    pub shadow: Option<crate::shadow::Shadow>,
    pub window_title: String,
    pub placement: ui::window::Placement,
    pub native: crate::graphics::NativeWindow,
    pub next_id: u64,
    pub untitled: u32,
    pub focus_editor: bool,
    pub last_watch: Instant,
    pub last_snapshot: Instant,
    pub snapshot_revisions: HashMap<DocumentId, u64>,
    pub exiting: bool,
    pub persist: bool,
    swallow_text: bool,
}

pub struct Launch {
    pub files: Vec<crate::cli::FileTarget>,
    pub persist: bool,
    pub read_only: bool,
    pub language: Option<String>,
}

impl App {
    pub fn new(ctx: &egui::Context, paths: Paths, launch: Launch) -> Self {
        let settings: Settings = settings::load(&paths.settings());
        match &settings.locale {
            Some(code) => bytepad_i18n::select(code),
            None => bytepad_i18n::select_system(),
        }
        let registry = LanguageRegistry::new();
        let broken = registry.load_user_dir(&paths.languages());
        let theme = Theme::load(&settings.theme, settings.styles.get(&settings.theme));
        let mut app = Self {
            automation: settings::load(&paths.automation()),
            saved_settings: settings.clone(),
            registry,
            theme,
            docs: HashMap::new(),
            panes: [PaneState::new(Pane::Main), PaneState::new(Pane::Second)],
            focused: Pane::Main,
            recent: Vec::new(),
            folders: Vec::new(),
            projects: Vec::new(),
            dialogs: Dialogs::default(),
            panels: Default::default(),
            find: Default::default(),
            results: Default::default(),
            completion: None,
            hint: None,
            recorder: Recorder::default(),
            clipboard: VecDeque::new(),
            toasts: Vec::new(),
            closing: Closing::default(),
            jobs: Jobs::new(ctx.clone()),
            overtype: false,
            distraction_free: false,
            shortcuts: HashMap::new(),
            begin_select: None,
            added_carets: Vec::new(),
            plugins: Default::default(),
            shadow: None,
            window_title: String::new(),
            placement: Default::default(),
            native: Default::default(),
            next_id: 1,
            untitled: 0,
            focus_editor: true,
            last_watch: Instant::now(),
            last_snapshot: Instant::now(),
            snapshot_revisions: HashMap::new(),
            exiting: false,
            persist: launch.persist,
            swallow_text: false,
            settings,
            paths,
        };
        ui::fonts::install(ctx, app.settings.font.as_deref());
        app.apply_appearance(ctx);
        app.rebuild_shortcuts();
        app.restore_session();
        app.open_targets(launch.files, launch.read_only, launch.language.as_deref());
        if app.panes[0].tabs.is_empty() {
            app.new_document();
        }
        for (path, error) in broken {
            app.toast(Tone::Error, format!("{}: {error}", path.display()));
        }
        app.load_plugins();
        app
    }

    pub fn apply_appearance(&mut self, ctx: &egui::Context) {
        self.theme = Theme::load(&self.settings.theme, self.settings.styles.get(&self.settings.theme));
        self.theme.install(ctx);
        ctx.set_zoom_factor(self.settings.zoom());
    }

    pub fn rebuild_shortcuts(&mut self) {
        let actions = Action::ALL
            .iter()
            .filter_map(|action| Some((self.shortcut(*action)?, Command::Action(*action))));
        let macros = self
            .automation
            .macros
            .iter()
            .filter_map(|(name, saved)| Some((saved.shortcut?, Command::RunMacro(name.clone()))));
        let runs = self
            .automation
            .runs
            .iter()
            .filter_map(|(name, saved)| Some((saved.shortcut?, Command::RunSaved(name.clone()))));
        let tabs = (1..=9u8).filter_map(|n| Some((Shortcut::parse(&format!("Ctrl+{n}"))?, Command::SelectTab(n))));
        let plugins = self
            .plugin_commands()
            .into_iter()
            .filter_map(|entry| Some((entry.shortcut?, entry.command)));
        self.shortcuts = tabs.chain(plugins).chain(actions).chain(macros).chain(runs).collect();
    }

    pub fn shortcut(&self, action: Action) -> Option<Shortcut> {
        match self.settings.shortcuts.get(action.id()) {
            Some(custom) => *custom,
            None => action.default_shortcut(),
        }
    }

    pub fn toast(&mut self, tone: Tone, text: impl Into<String>) {
        let text = text.into();
        self.toasts.retain(|t| t.text != text);
        if self.toasts.len() > 3 {
            self.toasts.remove(0);
        }
        let seconds = if tone == Tone::Error { 8 } else { 4 };
        self.toasts.push(Toast {
            text,
            tone,
            until: Instant::now() + Duration::from_secs(seconds),
        });
    }

    pub fn pane(&self) -> &PaneState {
        &self.panes[self.focused as usize]
    }

    pub fn pane_mut(&mut self) -> &mut PaneState {
        &mut self.panes[self.focused as usize]
    }

    pub fn current_id(&self) -> Option<DocumentId> {
        self.pane().current()
    }

    pub fn current(&self) -> Option<&OpenDocument> {
        self.docs.get(&self.current_id()?)
    }

    pub fn current_mut(&mut self) -> Option<&mut OpenDocument> {
        let id = self.current_id()?;
        self.docs.get_mut(&id)
    }

    pub fn edit<R>(&mut self, f: impl FnOnce(&mut Document, Pane) -> R) -> Option<R> {
        let pane = self.focused;
        let open = self.current_mut()?;
        let result = f(&mut open.doc, pane);
        self.pane_mut().view.reveal();
        Some(result)
    }

    pub fn is_split(&self) -> bool {
        !self.panes[1].tabs.is_empty()
    }

    pub fn activate(&mut self, pane: Pane, index: usize) {
        let state = &mut self.panes[pane as usize];
        if index >= state.tabs.len() {
            return;
        }
        let changed = state.active != index || self.focused != pane;
        state.active = index;
        state.reveal_tab = true;
        if changed {
            state.view.reset();
            self.completion = None;
            self.hint = None;
        }
        self.focused = pane;
        self.focus_editor = true;
        self.notify_activation();
    }

    pub fn activate_document(&mut self, id: DocumentId) -> bool {
        let order = [self.focused, self.focused.other()];
        for pane in order {
            if let Some(index) = self.panes[pane as usize].tabs.iter().position(|t| *t == id) {
                self.activate(pane, index);
                return true;
            }
        }
        false
    }

    fn poll_background(&mut self, ctx: &egui::Context) {
        self.handle_jobs(ctx);
        self.poll_plugins(ctx);
        let now = Instant::now();
        self.toasts.retain(|t| t.until > now);
        if let Some(next) = self.toasts.iter().map(|t| t.until).min() {
            ctx.request_repaint_after(next - now);
        }
        let monitoring = self.docs.values().any(|d| d.doc.monitoring);
        let interval = Duration::from_millis(if monitoring { 500 } else { 2000 });
        if now - self.last_watch >= interval {
            self.last_watch = now;
            self.check_files();
        }
        if ctx.input(|i| i.focused) || monitoring {
            ctx.request_repaint_after(interval);
        }
        if self.persist && now - self.last_snapshot >= Duration::from_secs(self.settings.snapshot_seconds.max(1)) {
            self.last_snapshot = now;
            self.store_session();
            self.store_settings();
        }
    }

    pub fn languages(&self) -> Vec<LanguageInfo> {
        let mut all = self.registry.ids();
        all.retain(|language| language.id != PLAIN_TEXT);
        all
    }

    fn take_shortcuts(&mut self, ctx: &egui::Context) -> Vec<Command> {
        if self.dialogs.captures_keys() {
            return Vec::new();
        }
        let typing_elsewhere = ctx.memory(|m| {
            m.focused()
                .is_some_and(|id| Pane::ALL.iter().all(|p| EditorView::id(*p) != id))
        }) && ctx.egui_wants_keyboard_input();
        let shortcuts = &self.shortcuts;
        let mut swallow = self.swallow_text;
        let mut commands = Vec::new();
        ctx.input_mut(|input| {
            input.events.retain(|event| {
                let Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } = event
                else {
                    if matches!(event, Event::Key { .. }) {
                        swallow = false;
                    }
                    return !(swallow && matches!(event, Event::Text(_)));
                };
                swallow = false;
                let shortcut = Shortcut::from_event(*modifiers, *key);
                let Some(command) = shortcuts.get(&shortcut) else {
                    return true;
                };
                let edits = matches!(command, Command::Action(a) if a.group() == crate::command::Group::Edit);
                if typing_elsewhere && edits {
                    return true;
                }
                commands.push(command.clone());
                swallow = true;
                false
            });
        });
        self.swallow_text = swallow;
        commands
    }

    fn handle_window(&mut self, ctx: &egui::Context) {
        self.placement.minimized = ctx.input(|i| i.viewport().minimized.unwrap_or(false));
        if ctx.input(|i| i.viewport().close_requested()) && !self.exiting {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.request_exit();
        }
        if self.exiting {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        let title = match self.current() {
            Some(open) => {
                let mark = if open.doc.is_modified() { "● " } else { "" };
                format!("{mark}{} — BytePad", open.doc.title)
            }
            None => "BytePad".into(),
        };
        if title != self.window_title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.window_title = title;
        }
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        for file in dropped {
            let path = file.path().to_owned();
            if path.is_dir() {
                self.add_folder(path);
            } else {
                self.open_path(&path);
            }
        }
    }

    pub fn frame(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.poll_background(&ctx);
        self.handle_window(&ctx);
        for command in self.take_shortcuts(&ctx) {
            self.run(&ctx, command);
        }
        let rect = ui.max_rect();
        ui::window::cast_shadow(self, &ctx, rect);
        ui::window::frame(self, ui, rect, |app, ui| {
            if !app.distraction_free {
                ui::titlebar::show(app, ui);
                if app.settings.show_toolbar {
                    ui::toolbar::show(app, ui);
                }
                if app.settings.show_status_bar {
                    ui::status::show(app, ui);
                }
            }
            ui::panels::show(app, ui);
            app.show_panes(ui);
        });
        ui::dialogs::show(self, &ctx);
        completion::show(self, &ctx);
        ui::toasts::show(self, &ctx);
        if self.focus_editor && !self.dialogs.captures_keys() {
            let id = EditorView::id(self.focused);
            ctx.memory_mut(|m| m.request_focus(id));
            self.focus_editor = false;
        }
        if self
            .settings
            .locale
            .as_deref()
            .is_some_and(|code| code != bytepad_i18n::current().code)
        {
            ctx.request_repaint();
        }
    }

    fn show_panes(&mut self, ui: &mut Ui) {
        let area = ui.available_rect_before_wrap();
        if !self.is_split() {
            self.show_pane(ui, Pane::Main, area);
            return;
        }
        const GAP: f32 = 5.0;
        let ratio = self.settings.split_ratio.clamp(0.15, 0.85);
        let vertical = self.settings.split_vertical;
        let (first, divider, second) = if vertical {
            let y = area.top() + area.height() * ratio;
            let bar = Rect::from_x_y_ranges(area.x_range(), y - GAP / 2.0..=y + GAP / 2.0);
            (area.with_max_y(bar.top()), bar, area.with_min_y(bar.bottom()))
        } else {
            let x = area.left() + area.width() * ratio;
            let bar = Rect::from_x_y_ranges(x - GAP / 2.0..=x + GAP / 2.0, area.y_range());
            (area.with_max_x(bar.left()), bar, area.with_min_x(bar.right()))
        };
        let response = ui.interact(divider, ui.scope_id().with("divider"), egui::Sense::click_and_drag());
        let color = if response.hovered() || response.dragged() {
            self.theme.accent
        } else {
            self.theme.border
        };
        ui.painter().rect_filled(divider.shrink(1.5), 0.0, color);
        if response.hovered() || response.dragged() {
            ui.ctx().set_cursor_icon(if vertical {
                egui::CursorIcon::ResizeVertical
            } else {
                egui::CursorIcon::ResizeHorizontal
            });
        }
        if response.double_clicked() {
            self.settings.split_ratio = 0.5;
        } else if let Some(pointer) = response.interact_pointer_pos().filter(|_| response.dragged()) {
            self.settings.split_ratio = if vertical {
                (pointer.y - area.top()) / area.height()
            } else {
                (pointer.x - area.left()) / area.width()
            };
        }
        self.show_pane(ui, Pane::Main, first);
        self.show_pane(ui, Pane::Second, second);
    }

    fn show_pane(&mut self, ui: &mut Ui, pane: Pane, area: Rect) {
        let mut child = ui.new_child(egui::UiBuilder::new().id_salt(("pane", pane)).max_rect(area));
        let ui = &mut child;
        ui.set_clip_rect(area.intersect(ui.clip_rect()));
        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
        if !self.distraction_free {
            ui::tabs::show(self, ui, pane);
        }
        let Some(id) = self.panes[pane as usize].current() else {
            return;
        };
        if self.settings.document_map && !self.distraction_free {
            ui::panels::map::show(self, ui, pane, id);
        }
        let Some(open) = self.docs.get_mut(&id) else {
            return;
        };
        let capture_keys = !self.dialogs.captures_keys() && self.focused == pane;
        let context = EditorContext {
            settings: &self.settings,
            theme: &self.theme,
            active: self.focused == pane,
            search: self.find.highlighter(),
            capture_keys,
        };
        let output = self.panes[pane as usize].view.show(ui, open, &context);
        if output.response.has_focus() && self.focused != pane {
            self.focused = pane;
            self.completion = None;
            self.notify_activation();
        }
        if output.scrolled {
            self.sync_scroll(pane);
            self.completion = None;
        }
        if output.zoom != 0 {
            self.settings.zoom = (self.settings.zoom + output.zoom).clamp(-10, 40);
        }
        if let Some(link) = output.link {
            ui.ctx().open_url(egui::OpenUrl::new_tab(link));
        }
        if output.response.clicked() {
            self.completion = None;
            self.hint = None;
        }
        if output.response.drag_started() || output.response.is_pointer_button_down_on() {
            self.settle_undo(pane);
        }
        output
            .response
            .context_menu(|ui| ui::menu::context(ui, |ui| ui::menu::editor_context(self, ui)));
        let ctx = ui.ctx().clone();
        for event in output.events {
            self.editor_event(&ctx, event);
        }
    }

    fn settle_undo(&mut self, pane: Pane) {
        if let Some(open) = self.panes[pane as usize]
            .current()
            .and_then(|id| self.docs.get_mut(&id))
        {
            open.doc.seal_undo();
        }
    }

    pub fn sync_scroll(&mut self, from: Pane) {
        if !self.is_split() {
            return;
        }
        let ids = Pane::ALL.map(|p| self.panes[p as usize].current());
        let [Some(source), Some(target)] = [ids[from as usize], ids[from.other() as usize]] else {
            return;
        };
        let aligned = ids
            .iter()
            .flatten()
            .all(|id| self.docs.get(id).is_some_and(OpenDocument::is_aligned));
        let vertical = aligned || self.settings.sync_vertical;
        let horizontal = aligned || self.settings.sync_horizontal;
        let Some(scroll) = self.docs.get(&source).map(|d| d.doc.view(from).scroll) else {
            return;
        };
        if let Some(open) = self.docs.get_mut(&target) {
            let view = open.doc.view_mut(from.other());
            if vertical {
                view.scroll.1 = scroll.1;
            }
            if horizontal {
                view.scroll.0 = scroll.0;
            }
        }
    }

    fn editor_event(&mut self, ctx: &egui::Context, event: EditorEvent) {
        if completion::intercept(self, ctx, &event) {
            return;
        }
        match event {
            EditorEvent::Step(step) => self.perform(ctx, step),
            EditorEvent::VisualMove { rows, extend } => {
                let pane = self.focused;
                let Some(id) = self.current_id() else { return };
                if let Some(open) = self.docs.get_mut(&id) {
                    self.panes[pane as usize]
                        .view
                        .move_rows(ctx, open, &self.theme, rows, extend);
                }
                self.after_caret_move();
            }
            EditorEvent::ColumnMove { lines, columns } => {
                let pane = self.focused;
                let Some(id) = self.current_id() else { return };
                if let Some(open) = self.docs.get_mut(&id) {
                    let width = open.indent(&self.settings).width;
                    self.panes[pane as usize]
                        .view
                        .move_block(&mut open.doc, lines, columns, width);
                }
            }
            EditorEvent::Scroll(rows) => {
                let pane = self.focused;
                if let Some(open) = self.current_mut() {
                    open.doc.view_mut(pane).scroll.1 += rows as f64;
                }
                self.sync_scroll(pane);
            }
            EditorEvent::AddCaret { down } => {
                let width = self.settings.indent.width;
                self.edit(|doc, pane| steps::add_caret(doc, pane, down, width));
            }
            EditorEvent::Escape => {
                if self.distraction_free {
                    self.run(ctx, Action::DistractionFree.into());
                }
                self.hint = None;
                self.edit(|doc, pane| {
                    let head = doc.selections(pane).primary().head;
                    doc.set_caret(pane, head);
                });
                self.find.dismiss_highlight();
            }
            EditorEvent::Cut => self.run(ctx, Action::Cut.into()),
            EditorEvent::Copy => self.run(ctx, Action::Copy.into()),
            EditorEvent::Preedit(_) => {}
        }
    }

    pub fn store_settings(&mut self) {
        if self.settings == self.saved_settings {
            return;
        }
        match settings::store(&self.paths.settings(), &self.settings) {
            Ok(()) => self.saved_settings = self.settings.clone(),
            Err(error) => {
                self.saved_settings = self.settings.clone();
                self.toast(Tone::Error, t!("error.settings", error = error));
            }
        }
    }

    fn finish(&mut self) {
        if self.persist {
            self.store_session();
            self.store_settings();
        }
        self.shadow = None;
    }

    pub fn store_automation(&mut self) {
        if let Err(error) = settings::store(&self.paths.automation(), &self.automation) {
            self.toast(Tone::Error, t!("error.settings", error = error));
        }
        self.rebuild_shortcuts();
    }

    pub fn toggle_panel(&mut self, panel: Panel) {
        self.settings.panel = (self.settings.panel != Some(panel)).then_some(panel);
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        self.frame(ui);
    }

    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        self.placement.minimized |= self.native.is_minimized();
        self.placement.save(storage);
    }

    fn persist_egui_memory(&self) -> bool {
        false
    }

    fn auto_save_interval(&self) -> Duration {
        Duration::from_secs(5)
    }

    #[cfg(not(windows))]
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.finish();
    }

    #[cfg(windows)]
    fn on_exit(&mut self) {
        self.finish();
    }
}
