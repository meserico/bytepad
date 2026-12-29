use super::{
    icons::{Icon, IconButton},
    theme,
};
use crate::{
    app::App,
    command::{Action, Command, Group, MarkAction},
};
use bytepad_core::encoding;
use bytepad_i18n::t;
use eframe::egui::{self, FontId, Rect, RichText, ScrollArea, Sense, Ui, Vec2, vec2};

#[derive(Clone, Copy)]
enum Node {
    Item(Action),
    Line,
    Sub(&'static str, &'static [Node]),
    Dynamic(fn(&mut App, &mut Ui)),
}

use Action as A;
use Node::{Dynamic, Item, Line, Sub};

static FILE: &[Node] = &[
    Item(A::New),
    Item(A::Open),
    Item(A::OpenFolder),
    Dynamic(recent),
    Line,
    Item(A::Save),
    Item(A::SaveAs),
    Item(A::SaveCopy),
    Item(A::SaveAll),
    Item(A::Reload),
    Line,
    Item(A::Rename),
    Item(A::Trash),
    Sub(
        "menu.open_with",
        &[
            Item(A::OpenContaining),
            Item(A::OpenTerminal),
            Item(A::OpenDefault),
        ],
    ),
    Line,
    Item(A::Close),
    Sub(
        "menu.close_more",
        &[
            Item(A::CloseAll),
            Item(A::CloseOthers),
            Item(A::CloseUnpinned),
            Item(A::CloseLeft),
            Item(A::CloseRight),
            Item(A::CloseUnchanged),
        ],
    ),
    Line,
    Sub(
        "menu.session",
        &[Item(A::LoadSession), Item(A::SaveSession)],
    ),
    Sub("menu.export", &[Item(A::ExportHtml), Item(A::ExportRtf)]),
    Item(A::Print),
    Line,
    Item(A::Exit),
];

static EDIT: &[Node] = &[
    Item(A::Undo),
    Item(A::Redo),
    Line,
    Item(A::Cut),
    Item(A::Copy),
    Item(A::Paste),
    Item(A::Delete),
    Item(A::SelectAll),
    Item(A::BeginEndSelect),
    Line,
    Sub(
        "menu.lines",
        &[
            Item(A::DuplicateLine),
            Item(A::DeleteLine),
            Item(A::CutLine),
            Item(A::CopyLine),
            Item(A::MoveLineUp),
            Item(A::MoveLineDown),
            Item(A::JoinLines),
            Item(A::SplitLines),
            Item(A::InsertAbove),
            Item(A::InsertBelow),
            Line,
            Item(A::RemoveDuplicates),
            Item(A::RemoveConsecutive),
            Item(A::RemoveEmpty),
            Item(A::RemoveBlank),
        ],
    ),
    Sub(
        "menu.sort",
        &[
            Item(A::SortLexAsc),
            Item(A::SortCaseAsc),
            Item(A::SortLocaleAsc),
            Item(A::SortIntAsc),
            Item(A::SortCommaAsc),
            Item(A::SortDotAsc),
            Item(A::SortLenAsc),
            Line,
            Item(A::SortLexDesc),
            Item(A::SortCaseDesc),
            Item(A::SortLocaleDesc),
            Item(A::SortIntDesc),
            Item(A::SortCommaDesc),
            Item(A::SortDotDesc),
            Item(A::SortLenDesc),
            Line,
            Item(A::ReverseLines),
            Item(A::ShuffleLines),
        ],
    ),
    Sub(
        "menu.case",
        &[
            Item(A::CaseUpper),
            Item(A::CaseLower),
            Item(A::CaseProper),
            Item(A::CaseProperBlend),
            Item(A::CaseSentence),
            Item(A::CaseSentenceBlend),
            Item(A::CaseInvert),
            Item(A::CaseRandom),
        ],
    ),
    Sub("menu.indent", &[Item(A::IndentMore), Item(A::IndentLess)]),
    Sub(
        "menu.comment",
        &[
            Item(A::CommentToggle),
            Item(A::CommentAdd),
            Item(A::CommentRemove),
            Item(A::BlockComment),
            Item(A::BlockUncomment),
        ],
    ),
    Sub(
        "menu.completion",
        &[
            Item(A::CompleteFunction),
            Item(A::CompleteWord),
            Item(A::CompletePath),
            Item(A::ParameterHint),
        ],
    ),
    Sub(
        "menu.eol",
        &[Item(A::EolCrlf), Item(A::EolLf), Item(A::EolCr)],
    ),
    Sub(
        "menu.blank",
        &[
            Item(A::TrimTrailing),
            Item(A::TrimLeading),
            Item(A::TrimBoth),
            Item(A::EolToSpace),
            Item(A::TrimAndJoin),
            Line,
            Item(A::TabsToSpaces),
            Item(A::SpacesToTabs),
            Item(A::SpacesToTabsLeading),
        ],
    ),
    Line,
    Sub(
        "menu.multi_select",
        &[
            Item(A::MultiSelectAll),
            Item(A::MultiSelectNext),
            Item(A::MultiSelectSkip),
            Item(A::MultiSelectUndo),
        ],
    ),
    Item(A::ColumnEditor),
    Sub(
        "menu.insert",
        &[
            Item(A::InsertDateShort),
            Item(A::InsertDateLong),
            Item(A::CharacterPanel),
        ],
    ),
    Sub(
        "menu.copy_info",
        &[
            Item(A::CopyPath),
            Item(A::CopyName),
            Item(A::CopyDir),
            Item(A::CopyAllNames),
            Item(A::CopyAllPaths),
        ],
    ),
    Sub(
        "menu.paste_special",
        &[
            Item(A::PasteHtml),
            Item(A::CopyBinary),
            Item(A::PasteBinary),
            Item(A::ClipboardPanel),
        ],
    ),
    Sub(
        "menu.selection",
        &[Item(A::OpenSelection), Item(A::SearchWeb), Item(A::Redact)],
    ),
    Line,
    Sub(
        "menu.read_only",
        &[
            Item(A::ReadOnly),
            Item(A::ReadOnlyAll),
            Item(A::ReadOnlyNone),
            Item(A::FileReadOnly),
        ],
    ),
];

static SEARCH: &[Node] = &[
    Item(A::Find),
    Item(A::FindInFiles),
    Item(A::FindNext),
    Item(A::FindPrevious),
    Item(A::SelectFindNext),
    Item(A::SelectFindPrevious),
    Item(A::Replace),
    Item(A::IncrementalSearch),
    Line,
    Item(A::ResultsPanel),
    Item(A::NextResult),
    Item(A::PreviousResult),
    Line,
    Item(A::GoTo),
    Item(A::GoToBrace),
    Item(A::SelectBrace),
    Line,
    Item(A::MarkDialog),
    Dynamic(marks),
    Item(A::CopyMarked),
    Item(A::ClearMarks),
    Line,
    Sub(
        "menu.bookmarks",
        &[
            Item(A::ToggleBookmark),
            Item(A::NextBookmark),
            Item(A::PreviousBookmark),
            Item(A::ClearBookmarks),
            Line,
            Item(A::CutBookmarked),
            Item(A::CopyBookmarked),
            Item(A::PasteBookmarked),
            Item(A::RemoveBookmarked),
            Item(A::RemoveUnbookmarked),
            Item(A::InvertBookmarks),
        ],
    ),
    Sub(
        "menu.changes",
        &[
            Item(A::NextChange),
            Item(A::PreviousChange),
            Item(A::ClearChanges),
        ],
    ),
    Item(A::FindCharacters),
];

static VIEW: &[Node] = &[
    Item(A::CommandPalette),
    Line,
    Item(A::AlwaysOnTop),
    Item(A::FullScreen),
    Item(A::DistractionFree),
    Line,
    Item(A::WordWrap),
    Sub(
        "menu.symbols",
        &[
            Item(A::ShowSpaces),
            Item(A::ShowEol),
            Item(A::ShowControl),
            Item(A::ShowIndentGuides),
            Item(A::ShowWrapSymbol),
        ],
    ),
    Sub(
        "menu.zoom",
        &[Item(A::ZoomIn), Item(A::ZoomOut), Item(A::ZoomReset)],
    ),
    Sub(
        "menu.panels",
        &[
            Item(A::WorkspacePanel),
            Item(A::ProjectPanel),
            Item(A::DocumentList),
            Item(A::FunctionList),
            Item(A::DocumentMap),
            Item(A::ClipboardPanel),
            Item(A::CharacterPanel),
            Line,
            Item(A::ToggleToolbar),
            Item(A::ToggleStatusBar),
        ],
    ),
    Line,
    Sub(
        "menu.tab",
        &[
            Item(A::FirstTab),
            Item(A::LastTab),
            Item(A::NextTab),
            Item(A::PreviousTab),
            Line,
            Item(A::MoveTabForward),
            Item(A::MoveTabBackward),
            Item(A::PinTab),
            Line,
            Dynamic(tab_colors),
        ],
    ),
    Sub(
        "menu.split",
        &[
            Item(A::MoveToOther),
            Item(A::CloneToOther),
            Item(A::MoveToInstance),
            Item(A::OpenInInstance),
            Line,
            Item(A::FocusOther),
            Item(A::SplitOrientation),
            Item(A::SyncVertical),
            Item(A::SyncHorizontal),
        ],
    ),
    Sub(
        "menu.fold",
        &[
            Item(A::FoldAll),
            Item(A::UnfoldAll),
            Item(A::FoldCurrent),
            Item(A::UnfoldCurrent),
            Line,
            Dynamic(fold_levels),
        ],
    ),
    Item(A::HideLines),
    Item(A::ShowHiddenLines),
    Line,
    Item(A::Monitor),
    Item(A::Summary),
];

static LANGUAGE: &[Node] = &[
    Dynamic(languages),
    Line,
    Item(A::DefineLanguage),
    Item(A::ImportLanguage),
];
static SETTINGS: &[Node] = &[
    Item(A::Preferences),
    Item(A::StyleConfigurator),
    Item(A::ShortcutMapper),
    Line,
    Dynamic(themes),
    Item(A::ToggleTheme),
    Dynamic(locales),
];
static TOOLS: &[Node] = &[
    Item(A::JsonFormat),
    Item(A::JsonMinify),
    Line,
    Item(A::Base64Encode),
    Item(A::Base64Decode),
    Item(A::UrlEncode),
    Item(A::UrlDecode),
    Line,
    Item(A::HashMd5),
    Item(A::HashSha1),
    Item(A::HashSha256),
    Item(A::HashSha512),
];
static MACRO: &[Node] = &[
    Item(A::MacroRecord),
    Item(A::MacroPlay),
    Item(A::MacroSave),
    Item(A::MacroRepeat),
    Dynamic(macros),
];
static RUN: &[Node] = &[Item(A::Run), Dynamic(runs)];
static PLUGINS: &[Node] = &[
    Dynamic(plugins),
    Item(A::PluginManager),
    Item(A::OpenPluginsFolder),
];
static HELP: &[Node] = &[
    Item(A::CommandLineHelp),
    Item(A::DebugInfo),
    Line,
    Item(A::About),
];

fn tree(group: Group) -> &'static [Node] {
    match group {
        Group::File => FILE,
        Group::Edit => EDIT,
        Group::Search => SEARCH,
        Group::View => VIEW,
        Group::Language => LANGUAGE,
        Group::Settings => SETTINGS,
        Group::Tools => TOOLS,
        Group::Macro => MACRO,
        Group::Run => RUN,
        Group::Plugins => PLUGINS,
        Group::Help => HELP,
    }
}

enum Top {
    Group(Group),
    Encoding,
}

impl Top {
    fn all() -> impl Iterator<Item = Self> {
        Group::ALL.into_iter().flat_map(|group| {
            let encoding = (group == Group::Language).then_some(Self::Encoding);
            encoding.into_iter().chain([Self::Group(group)])
        })
    }

    fn label(&self) -> &'static str {
        match self {
            Self::Group(group) => group.label(),
            Self::Encoding => t!("menu.encoding"),
        }
    }

    fn show(&self, app: &mut App, ui: &mut Ui) {
        prepare(ui);
        match self {
            Self::Group(group) => nodes(app, ui, tree(*group)),
            Self::Encoding => encodings(app, ui),
        }
    }
}

pub fn prepare(ui: &mut Ui) {
    ui.spacing_mut().item_spacing = vec2(0.0, 1.0);
    ui.spacing_mut().button_padding = vec2(10.0, 4.0);
    ui.spacing_mut().interact_size.y = 27.0;
    let widgets = &mut ui.style_mut().visuals.widgets;
    for state in [
        &mut widgets.inactive,
        &mut widgets.hovered,
        &mut widgets.active,
        &mut widgets.open,
    ] {
        state.bg_stroke = egui::Stroke::NONE;
    }
    widgets.inactive.weak_bg_fill = egui::Color32::TRANSPARENT;
    ui.set_min_width(210.0);
}

fn submenu(ui: &mut Ui, label: &str, contents: impl FnOnce(&mut Ui)) {
    let gutter = egui::Atom::custom(egui::IdSalt::new("menu_gutter"), vec2(12.0, 1.0));
    ui.menu_button((gutter, RichText::new(label).size(13.0)), |ui| {
        prepare(ui);
        contents(ui);
    });
}

pub fn bar(app: &mut App, ui: &mut Ui, limit: f32) {
    let font = FontId::proportional(13.0);
    let width: f32 = Top::all()
        .map(|top| {
            ui.painter()
                .layout_no_wrap(top.label().into(), font.clone(), app.theme.text)
                .size()
                .x
                + 16.0
        })
        .sum();
    egui::MenuBar::new().ui(ui, |ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.spacing_mut().button_padding = vec2(8.0, 5.0);
        if ui.cursor().left() + width <= limit {
            for top in Top::all() {
                ui.menu_button(RichText::new(top.label()).size(13.0), |ui| {
                    top.show(app, ui)
                });
            }
        } else {
            let gutter = egui::Atom::custom(egui::IdSalt::new("menu_icon"), Vec2::splat(18.0));
            let button = ui.menu_button(gutter, |ui| {
                prepare(ui);
                for top in Top::all() {
                    submenu(ui, top.label(), |ui| top.show(app, ui));
                }
            });
            let area = Rect::from_center_size(button.response.rect.center(), Vec2::splat(18.0));
            Icon::Menu.paint(ui.painter(), area, app.theme.text);
        }
    });
}

fn nodes(app: &mut App, ui: &mut Ui, list: &[Node]) {
    for node in list {
        match node {
            Item(action) => {
                action_item(app, ui, *action);
            }
            Line => separator(ui),
            Sub(label, children) => {
                submenu(ui, bytepad_i18n::tr(label), |ui| {
                    nodes(app, ui, children);
                });
            }
            Dynamic(show) => show(app, ui),
        }
    }
}

pub fn separator(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 9.0), Sense::hover());
    let stroke = egui::Stroke::new(
        1.0,
        ui.visuals()
            .widgets
            .inactive
            .fg_stroke
            .color
            .gamma_multiply(0.14),
    );
    ui.painter()
        .hline(rect.x_range().shrink(6.0), rect.center().y, stroke);
}

pub fn item(ui: &mut Ui, label: &str, hint: &str, checked: bool, enabled: bool) -> bool {
    let visuals = ui.visuals().clone();
    let text = visuals.widgets.inactive.fg_stroke.color;
    let muted = visuals.weak_text_color();
    let font = FontId::proportional(13.0);
    let label_galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), text);
    let hint_galley =
        ui.painter()
            .layout_no_wrap(hint.to_owned(), FontId::proportional(11.5), muted);
    let wanted = 28.0 + label_galley.size().x + 28.0 + hint_galley.size().x + 10.0;
    let size = vec2(wanted.max(ui.available_width()), 27.0);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    response
        .widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, enabled, checked, label));
    if enabled && (response.hovered() || response.has_focus()) {
        ui.painter().rect_filled(
            rect,
            theme::RADIUS_SMALL,
            visuals.hyperlink_color.gamma_multiply(0.18),
        );
    }
    let fade = if enabled { 1.0 } else { 0.4 };
    if checked {
        let area = Rect::from_center_size(rect.left_center() + vec2(14.0, 0.0), Vec2::splat(14.0));
        let at = |x: f32, y: f32| area.min + vec2(x, y);
        let stroke = egui::Stroke::new(1.8, visuals.hyperlink_color.gamma_multiply(fade));
        ui.painter()
            .line(vec![at(2.0, 7.5), at(5.5, 11.0), at(12.0, 3.5)], stroke);
    }
    let y = |height: f32| rect.center().y - height / 2.0;
    let label_at = egui::pos2(rect.left() + 28.0, y(label_galley.size().y));
    ui.painter()
        .galley_with_override_text_color(label_at, label_galley, text.gamma_multiply(fade));
    let hint_at = egui::pos2(
        rect.right() - 10.0 - hint_galley.size().x,
        y(hint_galley.size().y),
    );
    ui.painter()
        .galley_with_override_text_color(hint_at, hint_galley, muted.gamma_multiply(fade));
    let clicked = response.clicked();
    if clicked {
        ui.close();
    }
    clicked
}

pub fn action_item(app: &mut App, ui: &mut Ui, action: Action) -> bool {
    let hint = app.shortcut(action).map(|s| s.label()).unwrap_or_default();
    let clicked = item(
        ui,
        action.label(),
        &hint,
        app.is_checked(action),
        app.is_enabled(action),
    );
    if clicked {
        app.focus_editor = true;
        app.run(&ui.ctx().clone(), action.into());
    }
    clicked
}

pub fn command_item(app: &mut App, ui: &mut Ui, label: &str, checked: bool, command: Command) {
    if item(ui, label, "", checked, true) {
        app.focus_editor = true;
        app.run(&ui.ctx().clone(), command);
    }
}

fn recent(app: &mut App, ui: &mut Ui) {
    submenu(ui, t!("menu.recent"), |ui| {
        for path in app.recent.clone() {
            let label = path.display().to_string();
            command_item(app, ui, &label, false, Command::OpenPath(path));
        }
        if !app.recent.is_empty() {
            separator(ui);
        }
        for action in [A::RestoreClosed, A::OpenAllRecent, A::ClearRecent] {
            action_item(app, ui, action);
        }
    });
}

fn marks(app: &mut App, ui: &mut Ui) {
    let actions = [
        (MarkAction::All, t!("mark.all")),
        (MarkAction::One, t!("mark.one")),
        (MarkAction::Next, t!("mark.next")),
        (MarkAction::Previous, t!("mark.previous")),
        (MarkAction::Copy, t!("mark.copy")),
        (MarkAction::Clear, t!("mark.clear")),
    ];
    for (action, label) in actions {
        submenu(ui, label, |ui| {
            for style in 0..5u8 {
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(16.0, 27.0), Sense::hover());
                    ui.painter().circle_filled(
                        rect.center(),
                        5.0,
                        app.theme.marks[usize::from(style)].to_opaque(),
                    );
                    let label = t!("mark.style", n = style + 1);
                    command_item(app, ui, &label, false, Command::Mark(action, style));
                });
            }
        });
    }
}

pub const TAB_COLORS: [[u8; 3]; 5] = [
    [230, 92, 92],
    [236, 160, 62],
    [94, 184, 106],
    [78, 148, 240],
    [168, 114, 232],
];

pub fn tab_colors(app: &mut App, ui: &mut Ui) {
    let current = app.current().and_then(|d| d.doc.color);
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        ui.label(RichText::new(t!("menu.tab_color")).size(13.0));
        ui.add_space(8.0);
        for index in 0..=5u8 {
            let (rect, response) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
            let selected = current == index.checked_sub(1);
            if index == 0 {
                Icon::Close.paint(ui.painter(), rect.shrink(4.0), app.theme.muted);
            } else {
                let [r, g, b] = TAB_COLORS[usize::from(index) - 1];
                ui.painter()
                    .circle_filled(rect.center(), 7.0, egui::Color32::from_rgb(r, g, b));
            }
            if selected && index > 0 || response.hovered() {
                ui.painter().circle_stroke(
                    rect.center(),
                    10.0,
                    egui::Stroke::new(1.5, app.theme.text),
                );
            }
            if response.clicked() {
                app.run(&ui.ctx().clone(), Command::TabColor(index));
                ui.close();
            }
        }
    });
}

fn fold_levels(app: &mut App, ui: &mut Ui) {
    for (label, fold) in [
        (t!("menu.fold_level"), true),
        (t!("menu.unfold_level"), false),
    ] {
        submenu(ui, label, |ui| {
            for level in 1..=8u8 {
                let command = if fold {
                    Command::FoldLevel(level)
                } else {
                    Command::UnfoldLevel(level)
                };
                command_item(app, ui, &level.to_string(), false, command);
            }
        });
    }
}

pub fn languages(app: &mut App, ui: &mut Ui) {
    let current = app
        .current()
        .map(|d| d.doc.language.clone())
        .unwrap_or_default();
    command_item(
        app,
        ui,
        t!("plain_text"),
        current.is_empty(),
        Command::SetLanguage(String::new()),
    );
    let all = app.registry.ids();
    let mut start = 0;
    let initial = |name: &str| name.chars().next().map_or('#', |c| c.to_ascii_uppercase());
    while start < all.len() {
        let letter = initial(&all[start].name);
        let end = start
            + all[start..]
                .iter()
                .take_while(|l| initial(&l.name) == letter)
                .count();
        if end - start == 1 {
            let info = &all[start];
            command_item(
                app,
                ui,
                &info.name,
                info.id == current,
                Command::SetLanguage(info.id.clone()),
            );
        } else {
            submenu(ui, &letter.to_string(), |ui| {
                ScrollArea::vertical().max_height(520.0).show(ui, |ui| {
                    for info in &all[start..end] {
                        command_item(
                            app,
                            ui,
                            &info.name,
                            info.id == current,
                            Command::SetLanguage(info.id.clone()),
                        );
                    }
                });
            });
        }
        start = end;
    }
}

fn group_label(group: encoding::Group) -> &'static str {
    use encoding::Group as G;
    match group {
        G::Unicode => t!("encoding.unicode"),
        G::Arabic => t!("encoding.arabic"),
        G::Baltic => t!("encoding.baltic"),
        G::Celtic => t!("encoding.celtic"),
        G::CentralEuropean => t!("encoding.central_european"),
        G::Chinese => t!("encoding.chinese"),
        G::Cyrillic => t!("encoding.cyrillic"),
        G::Greek => t!("encoding.greek"),
        G::Hebrew => t!("encoding.hebrew"),
        G::Japanese => t!("encoding.japanese"),
        G::Korean => t!("encoding.korean"),
        G::NorthEuropean => t!("encoding.north_european"),
        G::Thai => t!("encoding.thai"),
        G::Turkish => t!("encoding.turkish"),
        G::Vietnamese => t!("encoding.vietnamese"),
        G::WesternEuropean => t!("encoding.western_european"),
    }
}

pub fn encodings(app: &mut App, ui: &mut Ui) {
    super::muted(ui, t!("encoding.reopen"));
    encoding_choices(app, ui, Command::SetEncoding);
    super::muted(ui, t!("encoding.convert"));
    encoding_choices(app, ui, Command::ConvertEncoding);
}

fn encoding_choices(app: &mut App, ui: &mut Ui, command: fn(String) -> Command) {
    let current = app.current().map(|d| d.doc.encoding.id).unwrap_or_default();
    for group in encoding::Group::ALL {
        let members = encoding::ALL.iter().filter(move |e| e.group == group);
        if group == encoding::Group::Unicode {
            for encoding in members {
                command_item(
                    app,
                    ui,
                    encoding.label,
                    encoding.id == current,
                    command(encoding.id.into()),
                );
            }
            continue;
        }
        submenu(ui, group_label(group), |ui| {
            for encoding in members {
                command_item(
                    app,
                    ui,
                    encoding.label,
                    encoding.id == current,
                    command(encoding.id.into()),
                );
            }
        });
    }
}

fn themes(app: &mut App, ui: &mut Ui) {
    submenu(ui, t!("menu.theme"), |ui| {
        for (id, name, _) in theme::list() {
            command_item(
                app,
                ui,
                name,
                app.settings.theme == id,
                Command::SetTheme(id.into()),
            );
        }
    });
}

fn locales(app: &mut App, ui: &mut Ui) {
    submenu(ui, t!("menu.locale"), |ui| {
        ScrollArea::vertical().max_height(520.0).show(ui, |ui| {
            let current = bytepad_i18n::current().code;
            for locale in bytepad_i18n::LOCALES {
                command_item(
                    app,
                    ui,
                    locale.name,
                    locale.code == current,
                    Command::SetLocale(locale.code.into()),
                );
            }
        });
    });
}

fn macros(app: &mut App, ui: &mut Ui) {
    if !app.automation.macros.is_empty() {
        separator(ui);
    }
    let names: Vec<String> = app.automation.macros.keys().cloned().collect();
    for name in names {
        command_item(app, ui, &name, false, Command::RunMacro(name.clone()));
    }
}

fn runs(app: &mut App, ui: &mut Ui) {
    if !app.automation.runs.is_empty() {
        separator(ui);
    }
    let names: Vec<String> = app.automation.runs.keys().cloned().collect();
    for name in names {
        command_item(app, ui, &name, false, Command::RunSaved(name.clone()));
    }
}

fn plugins(app: &mut App, ui: &mut Ui) {
    let list = app
        .plugins
        .as_ref()
        .map(|p| p.list().to_vec())
        .unwrap_or_default();
    for plugin in &list {
        submenu(ui, plugin.name.as_str(), |ui| {
            for command in &plugin.commands {
                if command.separator {
                    separator(ui);
                    continue;
                }
                let hint = command
                    .shortcut
                    .as_ref()
                    .and_then(crate::plugins::shortcut_label)
                    .unwrap_or_default();
                if item(ui, &command.name, &hint, command.checked, true) {
                    app.run(&ui.ctx().clone(), Command::Plugin(command.id.0 as u32));
                }
            }
        });
    }
    if !list.is_empty() {
        separator(ui);
    }
}

pub fn editor_context(app: &mut App, ui: &mut Ui) {
    prepare(ui);
    nodes(
        app,
        ui,
        &[
            Item(A::Undo),
            Item(A::Redo),
            Line,
            Item(A::Cut),
            Item(A::Copy),
            Item(A::Paste),
            Item(A::Delete),
            Item(A::SelectAll),
            Line,
            Item(A::MultiSelectNext),
            Item(A::MultiSelectAll),
            Item(A::CommentToggle),
            Line,
            Sub(
                "menu.case",
                &[
                    Item(A::CaseUpper),
                    Item(A::CaseLower),
                    Item(A::CaseProper),
                    Item(A::CaseSentence),
                    Item(A::CaseInvert),
                ],
            ),
            Sub(
                "menu.selection",
                &[Item(A::OpenSelection), Item(A::SearchWeb), Item(A::Redact)],
            ),
            Line,
            Item(A::ToggleBookmark),
            Item(A::HideLines),
        ],
    );
}

pub fn tab_context(app: &mut App, ui: &mut Ui) {
    prepare(ui);
    nodes(
        app,
        ui,
        &[
            Item(A::Close),
            Item(A::CloseOthers),
            Item(A::CloseUnpinned),
            Item(A::CloseLeft),
            Item(A::CloseRight),
            Item(A::CloseUnchanged),
            Line,
            Item(A::PinTab),
            Item(A::Save),
            Item(A::SaveAs),
            Item(A::Rename),
            Item(A::Trash),
            Item(A::Reload),
            Line,
            Item(A::OpenContaining),
            Item(A::OpenTerminal),
            Item(A::OpenDefault),
            Line,
            Item(A::ReadOnly),
            Item(A::CopyPath),
            Item(A::CopyName),
            Line,
            Item(A::MoveToOther),
            Item(A::CloneToOther),
            Item(A::MoveToInstance),
            Line,
            Dynamic(tab_colors),
        ],
    );
}

pub fn icon_action(app: &mut App, ui: &mut Ui, icon: Icon, action: Action) {
    let mut tooltip = action.label().to_owned();
    if let Some(shortcut) = app.shortcut(action) {
        tooltip = format!("{tooltip}  ({})", shortcut.label());
    }
    let response = IconButton::new(icon, &tooltip)
        .size(30.0)
        .selected(app.is_checked(action))
        .enabled(app.is_enabled(action))
        .show(ui);
    if response.clicked() {
        app.focus_editor = true;
        app.run(&ui.ctx().clone(), action.into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn collect(nodes: &[Node], found: &mut HashSet<Action>) {
        for node in nodes {
            match node {
                Item(action) => {
                    found.insert(*action);
                }
                Sub(label, children) => {
                    assert!(bytepad_i18n::has(label), "{label}");
                    collect(children, found);
                }
                _ => {}
            }
        }
    }

    #[test]
    fn every_action_is_reachable_from_the_menus() {
        let mut found: HashSet<Action> =
            [A::RestoreClosed, A::OpenAllRecent, A::ClearRecent].into();
        for group in Group::ALL {
            collect(tree(group), &mut found);
        }
        let missing: Vec<_> = Action::ALL.iter().filter(|a| !found.contains(a)).collect();
        assert!(missing.is_empty(), "{missing:?}");
    }
}
