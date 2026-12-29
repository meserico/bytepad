use crate::{
    app::{App, Tone, files::file_name},
    command::{Action, Command, Group},
    editor::{OpenDocument, decorations::Decorations},
    settings::{Panel, Paths, Settings},
    shortcut::Shortcut,
};
use bytepad_core::{
    document::{Document, DocumentId, MARK_STYLES, Pane},
    edit::Indent,
    encoding, file,
    history::EditKind,
    selection::{Selection, Selections},
    text::{self, Eol},
    transaction::Transaction,
};
use bytepad_i18n::t;
use bytepad_plugin::{self as api, Event, Permission, Request, Response, Widget};
use bytepad_plugin_runtime::{Failure, Host, Manifest, PluginRegistry, Root};
use eframe::egui;
use std::{
    collections::{BTreeMap, VecDeque},
    ops::Range,
    path::Path,
    time::{Duration, Instant},
};

const QUEUE: usize = 64;
const SETTLE: Duration = Duration::from_millis(150);
const MAX_GAP: usize = 1_000_000;
const MAX_LIST: usize = 10_000;
const MAX_DATA: usize = 8 * 1024 * 1024;

pub struct PluginPanel {
    pub plugin: String,
    pub id: String,
    pub title: String,
    pub widgets: Vec<Widget>,
}

#[derive(Clone)]
pub struct PluginDialog {
    pub plugin: String,
    pub id: String,
    pub title: String,
    pub confirm: String,
    pub widgets: Vec<Widget>,
    pub fresh: bool,
}

#[derive(Default)]
pub struct Plugins {
    pub registry: PluginRegistry,
    pub panels: Vec<PluginPanel>,
    pub status: BTreeMap<String, String>,
    busy: bool,
    consumed: bool,
    queue: VecDeque<Event>,
    seen: Option<(DocumentId, u64, Selections)>,
    changed_at: Option<Instant>,
}

pub struct PluginCommand {
    pub plugin: String,
    pub title: String,
    pub shortcut: Option<Shortcut>,
    pub command: Command,
}

pub fn shortcut_key(plugin: &str, command: &str) -> String {
    format!("plugin:{plugin}/{command}")
}

pub fn permission_label(permission: Permission) -> &'static str {
    match permission {
        Permission::Files => t!("plugin.files"),
        Permission::Clipboard => t!("plugin.clipboard"),
    }
}

pub fn plugin_id(id: DocumentId) -> api::DocumentId {
    api::DocumentId(id.0)
}

impl App {
    pub fn set_plugin_enabled(&mut self, id: &str, enabled: bool) {
        let Some(entry) = self.plugins.registry.get(id) else {
            return;
        };
        let name = id.to_owned();
        match (entry.builtin, enabled) {
            (true, true) => self.settings.enabled_plugins.insert(name),
            (true, false) => self.settings.enabled_plugins.remove(id),
            (false, true) => self.settings.disabled_plugins.remove(id),
            (false, false) => self.settings.disabled_plugins.insert(name),
        };
        self.forget_plugin(id);
        self.plugins.registry.set_enabled(id, enabled);
        self.rebuild_shortcuts();
        if enabled {
            let startup = self.startup_event();
            self.send_if_wanted(id, startup);
            for event in self.open_document_events() {
                self.send_if_wanted(id, event);
            }
        }
    }

    fn open_document_events(&self) -> Vec<Event> {
        let mut ids: Vec<DocumentId> = self.docs.keys().copied().collect();
        ids.sort_by_key(|id| id.0);
        let opened = ids.into_iter().map(|id| Event::DocumentOpened {
            document: plugin_id(id),
        });
        let active = self.current_id().map(|id| Event::DocumentActivated {
            document: plugin_id(id),
        });
        opened.chain(active).collect()
    }

    fn send_if_wanted(&mut self, id: &str, event: Event) {
        let kind = event.kind();
        let entry = self.plugins.registry.get(id);
        if entry.is_some_and(|e| kind.is_some_and(|kind| e.manifest.events.contains(&kind))) {
            self.send_to_plugin(id, event);
        }
    }

    fn startup_event(&self) -> Event {
        Event::Startup {
            locale: bytepad_i18n::current().code.into(),
            dark: self.theme.dark,
        }
    }

    fn forget_plugin(&mut self, id: &str) {
        self.plugins.panels.retain(|panel| panel.plugin != id);
        self.plugins.status.remove(id);
        if self.dialogs.plugin.as_ref().is_some_and(|dialog| dialog.plugin == id) {
            self.dialogs.plugin = None;
        }
        for open in self.docs.values_mut() {
            open.undecorate(id);
        }
    }

    pub fn load_plugins(&mut self) {
        let ids: Vec<String> = self
            .plugins
            .registry
            .entries
            .iter()
            .map(|e| e.manifest.id.clone())
            .collect();
        ids.iter().for_each(|id| self.forget_plugin(id));
        self.plugins = Plugins::default();
        if self.settings.plugins_enabled {
            let (own, bundled) = (self.paths.plugins(), Paths::bundled_plugins());
            let settings = &self.settings;
            let not_disabled = |id: &str| !settings.disabled_plugins.contains(id);
            let turned_on = |id: &str| settings.enabled_plugins.contains(id);
            let mut roots = vec![Root {
                path: &own,
                builtin: false,
                enabled: &not_disabled,
            }];
            roots.extend(bundled.iter().map(|path| Root {
                path,
                builtin: true,
                enabled: &turned_on,
            }));
            self.plugins.registry = PluginRegistry::discover(&roots, bytepad_i18n::current().code);
        }
        self.rebuild_shortcuts();
        let startup = self.startup_event();
        self.notify(startup);
        for event in self.open_document_events() {
            self.notify(event);
        }
    }

    pub fn plugin_commands(&self) -> Vec<PluginCommand> {
        let locale = bytepad_i18n::current().code;
        let active = self.plugins.registry.entries.iter().filter(|e| e.is_active());
        active
            .flat_map(|entry| {
                entry.manifest.commands.iter().map(|definition| {
                    let key = shortcut_key(&entry.manifest.id, &definition.id);
                    let declared = definition.shortcut.as_deref().and_then(Shortcut::parse);
                    PluginCommand {
                        plugin: bytepad_i18n::arrange(entry.name()).into_owned(),
                        title: bytepad_i18n::arrange(entry.command_title(definition, locale)).into_owned(),
                        shortcut: self.settings.shortcuts.get(&key).copied().unwrap_or(declared),
                        command: Command::Plugin {
                            plugin: entry.manifest.id.clone(),
                            command: definition.id.clone(),
                        },
                    }
                })
            })
            .collect()
    }

    pub fn run_plugin(&mut self, plugin: &str, command: String) {
        self.send_to_plugin(plugin, Event::Command { id: command });
    }

    pub fn send_to_plugin(&mut self, plugin: &str, event: Event) {
        self.with_plugins(|registry, host| registry.send(plugin, &event, host).err().into_iter().collect());
    }

    pub fn notify(&mut self, event: Event) {
        if self.plugins.busy {
            if self.plugins.queue.len() < QUEUE {
                self.plugins.queue.push_back(event);
            }
        } else if self.plugins.registry.wants(&event) {
            self.with_plugins(|registry, host| registry.broadcast(&event, host));
        }
    }

    pub fn is_consumed(&mut self, event: Event) -> bool {
        self.plugins.consumed = false;
        self.notify(event);
        std::mem::take(&mut self.plugins.consumed)
    }

    pub fn notify_activation(&mut self) {
        if let Some(id) = self.current_id() {
            self.notify(Event::DocumentActivated {
                document: plugin_id(id),
            });
        }
    }

    fn with_plugins(&mut self, f: impl FnOnce(&mut PluginRegistry, &mut dyn Host) -> Vec<Failure>) {
        if self.plugins.busy {
            return;
        }
        self.plugins.busy = true;
        let mut registry = std::mem::take(&mut self.plugins.registry);
        for open in self.docs.values_mut() {
            open.doc.begin_group();
        }
        let grouped: Vec<DocumentId> = self.docs.keys().copied().collect();
        let failures = f(&mut registry, &mut Port { app: self });
        for id in grouped {
            if let Some(open) = self.docs.get_mut(&id) {
                open.doc.end_group();
            }
        }
        self.plugins.registry = registry;
        self.plugins.busy = false;
        self.plugins.seen = self.observe();
        for Failure { id, plugin, error } in failures {
            let text = if error.is_fatal() {
                self.forget_plugin(&id);
                t!("plugin.crashed", name = plugin)
            } else {
                format!("{plugin}: {error}")
            };
            self.toast(Tone::Error, text);
        }
    }

    fn observe(&self) -> Option<(DocumentId, u64, Selections)> {
        let open = self.current()?;
        Some((
            open.doc.id(),
            open.doc.revision(),
            open.doc.selections(self.focused).clone(),
        ))
    }

    pub fn poll_plugins(&mut self, ctx: &egui::Context) {
        for _ in 0..self.plugins.queue.len() {
            if let Some(event) = self.plugins.queue.pop_front() {
                self.notify(event);
            }
        }
        if self.plugins.registry.entries.is_empty() {
            return;
        }
        let now = self.observe();
        if now == self.plugins.seen {
            self.plugins.changed_at = None;
            return;
        }
        let since = *self.plugins.changed_at.get_or_insert_with(Instant::now);
        if since.elapsed() < SETTLE {
            ctx.request_repaint_after(SETTLE);
            return;
        }
        self.plugins.changed_at = None;
        let before = std::mem::replace(&mut self.plugins.seen, now.clone());
        let Some((id, revision, selections)) = now else { return };
        let document = plugin_id(id);
        let same = before.filter(|b| b.0 == id);
        if same.as_ref().is_some_and(|b| b.1 != revision) {
            self.notify(Event::TextChanged { document });
        } else if same.is_some_and(|b| b.2 != selections) {
            self.notify(Event::SelectionChanged { document });
        }
    }

    pub fn review_plugin(&mut self, path: &Path) {
        let folder = path.parent().unwrap_or(path);
        match Manifest::load(folder) {
            Ok(manifest) => self.dialogs.install_plugin = Some((path.to_owned(), manifest)),
            Err(error) => self.toast(Tone::Error, t!("plugin.invalid", error = error)),
        }
    }

    pub fn install_plugin(&mut self, path: &Path) {
        match bytepad_plugin_runtime::install(path, &self.paths.plugins()) {
            Ok(()) => self.load_plugins(),
            Err(error) => self.toast(Tone::Error, t!("plugin.invalid", error = error)),
        }
    }
}

fn prepare(doc: &Document, wanted: api::Decorations) -> Decorations {
    let count = doc.rope().len_lines();
    let mut spans: Vec<_> = wanted
        .spans
        .iter()
        .map(|(range, tone)| (to_chars(doc, range), *tone))
        .collect();
    let mut colors: Vec<_> = wanted
        .colors
        .iter()
        .map(|(range, color)| (to_chars(doc, range), *color))
        .collect();
    let mut lines: Vec<_> = wanted.lines.into_iter().filter(|(line, _)| *line < count).collect();
    let mut gaps: Vec<_> = wanted
        .gaps
        .into_iter()
        .filter(|(line, rows)| *line < count && *rows > 0)
        .collect();
    spans.sort_by_key(|(range, _)| range.start);
    colors.sort_by_key(|(range, _)| range.start);
    lines.sort_by_key(|(line, _)| *line);
    gaps.sort_by_key(|(line, _)| *line);
    gaps.iter_mut().for_each(|(_, rows)| *rows = (*rows).min(MAX_GAP));
    Decorations {
        lines,
        spans,
        colors,
        gaps,
        lead: wanted.lead.min(MAX_GAP),
        aligned: wanted.aligned,
    }
}

struct Port<'a> {
    app: &'a mut App,
}

fn is_allowed(action: Action) -> bool {
    let group = matches!(action.group(), Group::Edit | Group::Search | Group::View | Group::Tools);
    let reaches_out = matches!(
        action,
        Action::Cut
            | Action::Copy
            | Action::Paste
            | Action::CutLine
            | Action::CopyLine
            | Action::CopyPath
            | Action::CopyName
            | Action::CopyDir
            | Action::CopyAllNames
            | Action::CopyAllPaths
            | Action::CopyBinary
            | Action::PasteBinary
            | Action::PasteHtml
            | Action::CopyMarked
            | Action::CutBookmarked
            | Action::CopyBookmarked
            | Action::PasteBookmarked
            | Action::HashMd5
            | Action::HashSha1
            | Action::HashSha256
            | Action::HashSha512
            | Action::OpenSelection
            | Action::SearchWeb
            | Action::FileReadOnly
            | Action::MoveToInstance
            | Action::OpenInInstance
    );
    group && !reaches_out
}

fn to_chars(doc: &Document, range: &Range<usize>) -> Range<usize> {
    let end = doc.rope().len_bytes();
    let start = doc.rope().byte_to_char(range.start.min(end));
    start..doc.rope().byte_to_char(range.end.min(end)).max(start)
}

fn describe(open: &OpenDocument, settings: &Settings) -> api::DocumentInfo {
    let doc = &open.doc;
    let indent = open.indent(settings);
    api::DocumentInfo {
        id: plugin_id(doc.id()),
        title: doc.title.clone(),
        path: doc.path.as_ref().map(|p| p.display().to_string()),
        language: doc.language.clone(),
        encoding: doc.encoding.id.into(),
        line_ending: match doc.eol {
            Eol::Crlf => "crlf",
            Eol::Lf => "lf",
            Eol::Cr => "cr",
        }
        .into(),
        indent: api::Indent {
            width: indent.width,
            use_spaces: indent.use_spaces,
        },
        modified: doc.is_modified(),
        read_only: doc.is_read_only(),
        length: doc.rope().len_bytes(),
        lines: doc.rope().len_lines(),
    }
}

impl Host for Port<'_> {
    fn answer(&mut self, plugin: &str, request: Request) -> Response {
        self.handle(plugin, request).unwrap_or_else(Response::Failed)
    }
}

type Answer = Result<Response, String>;

impl Port<'_> {
    fn pane(&self, id: DocumentId) -> Pane {
        let focused = self.app.focused;
        let shown = |pane: Pane| self.app.panes[pane as usize].tabs.contains(&id);
        if shown(focused) { focused } else { focused.other() }
    }

    fn open(&mut self, id: api::DocumentId) -> Result<(&mut OpenDocument, Pane), String> {
        let id = DocumentId(id.0);
        let pane = self.pane(id);
        let open = self.app.docs.get_mut(&id).ok_or("unknown document")?;
        Ok((open, pane))
    }

    fn with(&mut self, id: api::DocumentId, f: impl FnOnce(&mut Document, Pane) -> Response) -> Answer {
        self.open(id).map(|(open, pane)| f(&mut open.doc, pane))
    }

    fn handle(&mut self, plugin: &str, request: Request) -> Answer {
        match request {
            Request::Active => Ok(Response::Document(self.app.current_id().map(plugin_id))),
            Request::Documents => {
                let mut list: Vec<_> = self
                    .app
                    .docs
                    .values()
                    .map(|d| describe(d, &self.app.settings))
                    .collect();
                list.sort_by_key(|d| d.id.0);
                Ok(Response::Documents(list))
            }
            Request::Info(id) => {
                let open = self.app.docs.get(&DocumentId(id.0)).ok_or("unknown document")?;
                Ok(Response::Info(describe(open, &self.app.settings)))
            }
            Request::Activate(id) => match self.app.activate_document(DocumentId(id.0)) {
                true => Ok(Response::Done),
                false => Err("unknown document".into()),
            },
            Request::NewDocument { text, language } => {
                let id = self.app.new_document();
                self.app.set_language(id, &language);
                self.app.edit(|doc, pane| doc.paste(pane, &text));
                Ok(Response::Document(Some(plugin_id(id))))
            }
            Request::SetLanguage { document, language } => {
                self.open(document)?;
                self.app.set_language(DocumentId(document.0), &language);
                Ok(Response::Done)
            }
            Request::Text { document, range } => self.with(document, |doc, _| {
                let range = range.map_or(0..doc.len(), |r| to_chars(doc, &r));
                Response::Text(Some(doc.slice(range)))
            }),
            Request::Lines { document, range } => self.with(document, |doc, _| {
                let last = range.end.min(doc.rope().len_lines());
                Response::Names(
                    (range.start..last)
                        .map(|line| text::line_text(doc.rope(), line))
                        .collect(),
                )
            }),
            Request::LineAt { document, position } => self.with(document, |doc, _| {
                Response::Number(doc.rope().byte_to_line(position.min(doc.rope().len_bytes())))
            }),
            Request::LineStart { document, line } => self.with(document, |doc, _| {
                Response::Number(doc.rope().line_to_byte(line.min(doc.rope().len_lines())))
            }),
            Request::Edit { document, edits } => self.edit(document, edits),
            Request::Selections(document) => self.with(document, |doc, pane| {
                let byte = |at: usize| doc.rope().char_to_byte(at.min(doc.len()));
                let list = doc.selections(pane).iter();
                Response::Selections(
                    list.map(|s| api::Selection {
                        anchor: byte(s.anchor),
                        caret: byte(s.head),
                    })
                    .collect(),
                )
            }),
            Request::SetSelections { document, selections } => {
                let answer = self.with(document, |doc, pane| {
                    let char = |at: usize| to_chars(doc, &(at..at)).start;
                    let list = selections
                        .iter()
                        .take(MAX_LIST)
                        .map(|s| Selection::new(char(s.anchor), char(s.caret)));
                    doc.set_selections(pane, Selections::from_ranges(list.collect(), 0));
                    Response::Done
                });
                self.app.pane_mut().view.reveal();
                answer
            }
            Request::Mark {
                document,
                style,
                ranges,
            } => self.with(document, |doc, _| {
                let list: Vec<_> = ranges.iter().map(|r| to_chars(doc, r)).collect();
                doc.add_marks(usize::from(style) % MARK_STYLES, list);
                Response::Done
            }),
            Request::ClearMarks { document, style } => self.with(document, |doc, _| {
                doc.clear_marks(Some(usize::from(style) % MARK_STYLES));
                Response::Done
            }),
            Request::Bookmarks(document) => {
                self.with(document, |doc, _| Response::Numbers(doc.bookmarked_lines().collect()))
            }
            Request::SetBookmarks { document, lines } => self.with(document, |doc, _| {
                doc.clear_bookmarks();
                let count = doc.rope().len_lines();
                for line in lines.into_iter().filter(|line| *line < count).take(MAX_LIST) {
                    doc.set_bookmark(line);
                }
                Response::Done
            }),
            Request::Notify { text, tone } => {
                let tone = match tone {
                    api::Tone::Info => Tone::Info,
                    api::Tone::Success => Tone::Success,
                    api::Tone::Error => Tone::Error,
                };
                self.app.toast(tone, text.chars().take(500).collect::<String>());
                Ok(Response::Done)
            }
            Request::SetStatus(status) => {
                let status: String = status.chars().take(80).collect();
                if status.is_empty() {
                    self.app.plugins.status.remove(plugin);
                } else {
                    self.app.plugins.status.insert(plugin.to_owned(), status);
                }
                Ok(Response::Done)
            }
            Request::ShowPanel {
                panel,
                title,
                mut widgets,
            } => {
                widgets.truncate(MAX_LIST);
                self.show_panel(plugin, panel, title, widgets);
                Ok(Response::Done)
            }
            Request::HidePanel(panel) => {
                self.app
                    .plugins
                    .panels
                    .retain(|p| !(p.plugin == plugin && p.id == panel));
                if self.app.plugins.panels.is_empty() && self.app.settings.panel == Some(Panel::Plugins) {
                    self.app.settings.panel = None;
                }
                Ok(Response::Done)
            }
            Request::ShowDialog {
                dialog,
                title,
                confirm,
                mut widgets,
            } => {
                widgets.truncate(MAX_LIST);
                self.app.dialogs.plugin = Some(PluginDialog {
                    plugin: plugin.to_owned(),
                    id: dialog,
                    title,
                    confirm,
                    widgets,
                    fresh: true,
                });
                Ok(Response::Done)
            }
            Request::Decorate { document, decorations } => {
                let (open, _) = self.open(document)?;
                open.decorate(plugin, prepare(&open.doc, decorations));
                Ok(Response::Done)
            }
            Request::SideBySide { left, right } => {
                self.open(left)?;
                self.open(right)?;
                self.app.show_side_by_side(DocumentId(left.0), DocumentId(right.0));
                Ok(Response::Done)
            }
            Request::SetIndent { document, indent } => {
                let (open, _) = self.open(document)?;
                open.indent = Some(Indent {
                    width: indent.width.clamp(1, 32),
                    use_spaces: indent.use_spaces,
                });
                Ok(Response::Done)
            }
            Request::SetFormat {
                document,
                encoding,
                line_ending,
            } => self.set_format(document, encoding, line_ending),
            Request::Translate(key) => Ok(Response::Text(Some(key))),
            Request::Consume => {
                self.app.plugins.consumed = true;
                Ok(Response::Done)
            }
            Request::Random(count) => {
                let words =
                    (0..count.min(4096).div_ceil(8)).flat_map(|_| bytepad_core::lines::random_u64().to_le_bytes());
                Ok(Response::Bytes(words.take(count).collect()))
            }
            Request::Now => {
                let now = jiff::Zoned::now();
                Ok(Response::Time(api::Time {
                    seconds: now.timestamp().as_second(),
                    millis: now.timestamp().subsec_millisecond().unsigned_abs().into(),
                    offset: now.offset().seconds(),
                }))
            }
            Request::RunAction(id) => {
                let action = Action::ALL.iter().copied().find(|a| a.id() == id && is_allowed(*a));
                let action = action.ok_or_else(|| format!("action not available: {id}"))?;
                let ctx = self.app.jobs.ctx().clone();
                self.app.run(&ctx, action.into());
                Ok(Response::Done)
            }
            Request::LoadData(key) => Ok(Response::Text(self.data(plugin).remove(&key))),
            Request::StoreData { key, value } => self.store_data(plugin, key, value),
            Request::ReadClipboard => Ok(Response::Text(crate::platform::clipboard_text())),
            Request::WriteClipboard(text) => {
                self.app.copy_text(text);
                Ok(Response::Done)
            }
            Request::ReadFile(path) => {
                let limit = self.app.settings.large_file_mb * 1024 * 1024;
                let size = std::fs::metadata(&path).map_err(|e| e.to_string())?.len();
                if size > limit.min(64 * 1024 * 1024) {
                    return Err("file too large".into());
                }
                let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
                Ok(Response::Text(Some(
                    encoding::detect(&bytes).decode(&bytes).into_owned(),
                )))
            }
            Request::WriteFile { path, text } => {
                file::write_atomic(Path::new(&path), text.as_bytes()).map_err(|e| e.to_string())?;
                Ok(Response::Done)
            }
            Request::ListFolder(path) => {
                let entries = std::fs::read_dir(path).map_err(|e| e.to_string())?;
                let mut names: Vec<String> = entries.flatten().take(MAX_LIST).map(|e| file_name(&e.path())).collect();
                names.sort();
                Ok(Response::Names(names))
            }
            Request::OpenFile(path) => {
                let id = self
                    .app
                    .open_path(Path::new(&path))
                    .ok_or("the file cannot be opened")?;
                Ok(Response::Document(Some(plugin_id(id))))
            }
        }
    }

    fn edit(&mut self, document: api::DocumentId, edits: Vec<api::Edit>) -> Answer {
        let (open, pane) = self.open(document)?;
        if open.doc.is_read_only() {
            return Err("the document is read-only".into());
        }
        let edits: Vec<_> = edits
            .into_iter()
            .map(|edit| {
                let range = to_chars(&open.doc, &edit.range);
                (range.start, range.end, open.doc.eol.convert(&edit.text))
            })
            .collect();
        let tx = Transaction::replace_all(open.doc.rope(), edits);
        open.doc.apply(pane, tx, None, EditKind::Other);
        Ok(Response::Done)
    }

    fn set_format(&mut self, id: api::DocumentId, encoding: Option<String>, ending: Option<String>) -> Answer {
        let encoding = match encoding {
            Some(name) => Some(encoding::ALL.iter().find(|e| e.id == name).ok_or("unknown encoding")?),
            None => None,
        };
        let eol = match ending.as_deref() {
            Some("lf") => Some(Eol::Lf),
            Some("crlf") => Some(Eol::Crlf),
            Some("cr") => Some(Eol::Cr),
            Some(_) => return Err("unknown line ending".into()),
            None => None,
        };
        self.with(id, |doc, pane| {
            if let Some(encoding) = encoding.filter(|e| e.id != doc.encoding.id) {
                doc.encoding = encoding;
                doc.mark_unsaved();
            }
            if let Some(eol) = eol.filter(|eol| *eol != doc.eol) {
                doc.set_eol(pane, eol);
            }
            Response::Done
        })
    }

    fn show_panel(&mut self, plugin: &str, id: String, title: String, widgets: Vec<Widget>) {
        let panels = &mut self.app.plugins.panels;
        let new = PluginPanel {
            plugin: plugin.to_owned(),
            id,
            title,
            widgets,
        };
        match panels.iter_mut().find(|p| p.plugin == new.plugin && p.id == new.id) {
            Some(panel) => *panel = new,
            None => {
                panels.push(new);
                self.app.settings.panel = Some(Panel::Plugins);
            }
        }
    }

    fn data(&self, plugin: &str) -> BTreeMap<String, String> {
        crate::settings::load(&self.app.paths.plugin_config().join(format!("{plugin}.json")))
    }

    fn store_data(&mut self, plugin: &str, key: String, value: Option<String>) -> Answer {
        let mut data = self.data(plugin);
        match value {
            Some(value) => data.insert(key, value),
            None => data.remove(&key),
        };
        if data.iter().map(|(k, v)| k.len() + v.len()).sum::<usize>() > MAX_DATA {
            return Err("too much stored data".into());
        }
        let path = self.app.paths.plugin_config().join(format!("{plugin}.json"));
        crate::settings::store(&path, &data).map_err(|e| e.to_string())?;
        Ok(Response::Done)
    }
}
