use super::{
    super::{icons::Icon, theme},
    Row, filter_box,
};
use crate::app::App;
use bytepad_core::{document::Pane, text};
use bytepad_i18n::t;
use bytepad_syntax::SymbolKind;
use eframe::egui::{Align2, FontId, ScrollArea, Sense, Stroke, Ui, vec2};
use std::path::Path;

pub fn documents(app: &mut App, ui: &mut Ui) {
    filter_box(app, ui);
    let filter = app.panels.filter.to_lowercase();
    let mut chosen = None;
    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        for pane in Pane::ALL {
            let state = &app.panes[pane as usize];
            for (index, id) in state.tabs.iter().enumerate() {
                let Some(open) = app.docs.get(id) else {
                    continue;
                };
                if !open.doc.title.to_lowercase().contains(&filter) {
                    continue;
                }
                let folder = open
                    .doc
                    .path
                    .as_deref()
                    .and_then(Path::parent)
                    .map(|p| p.display().to_string())
                    .unwrap_or_default();
                let color = if open.doc.is_modified() {
                    app.theme.warning
                } else {
                    app.theme.muted
                };
                let row = Row {
                    depth: 0,
                    icon: Some((Icon::File, color)),
                    arrow: None,
                    text: &open.doc.title,
                    detail: &folder,
                    selected: app.focused == pane && index == state.active,
                };
                let response = row.show(app, ui);
                if response.clicked() {
                    chosen = Some((pane, index, false));
                } else if response.middle_clicked() {
                    chosen = Some((pane, index, true));
                }
            }
        }
    });
    if let Some((pane, index, close)) = chosen {
        if close {
            app.close_tab(pane, index);
        } else {
            app.activate(pane, index);
        }
    }
}

pub fn functions(app: &mut App, ui: &mut Ui) {
    ui.checkbox(&mut app.panels.sort_symbols, t!("panel.sort"));
    filter_box(app, ui);
    let Some(open) = app.current() else { return };
    let (id, revision, language) = (
        open.doc.id(),
        open.doc.revision(),
        open.doc.language.clone(),
    );
    let fresh = app
        .panels
        .symbols
        .as_ref()
        .is_some_and(|s| (s.0, s.1, &s.2) == (id, revision, &language));
    if !fresh {
        let symbols = open.language().map(|l| {
            let rope = open.doc.rope();
            let lines: Vec<String> = (0..rope.len_lines().min(200_000))
                .map(|line| text::line_text(rope, line))
                .collect();
            l.symbols(&mut lines.iter().map(String::as_str))
        });
        app.panels.symbols = Some((id, revision, language, symbols.unwrap_or_default()));
    }
    let Some((_, _, _, symbols)) = &app.panels.symbols else {
        return;
    };
    if symbols.is_empty() {
        super::super::muted(ui, t!("panel.no_symbols"));
        return;
    }
    let filter = app.panels.filter.to_lowercase();
    let mut order: Vec<usize> = (0..symbols.len())
        .filter(|i| symbols[*i].name.to_lowercase().contains(&filter))
        .collect();
    if app.panels.sort_symbols {
        order.sort_by_cached_key(|i| symbols[*i].name.to_lowercase());
    }
    let caret = app.current().map_or(0, |d| d.doc.caret_line(app.focused));
    let current = symbols.iter().rposition(|s| s.line <= caret);
    let mut target = None;
    ScrollArea::vertical()
        .auto_shrink(false)
        .show_rows(ui, 25.0, order.len(), |ui, range| {
            for index in &order[range] {
                let symbol = &symbols[*index];
                let (icon, color) = match symbol.kind {
                    SymbolKind::Function => (Icon::Function, app.theme.accent),
                    SymbolKind::Class => (Icon::Project, app.theme.warning),
                    SymbolKind::Heading | SymbolKind::Section => (Icon::List, app.theme.success),
                    SymbolKind::Other => (Icon::Bookmark, app.theme.muted),
                };
                let nested = symbol.parent.is_some() && !app.panels.sort_symbols;
                let row = Row {
                    depth: usize::from(nested),
                    icon: Some((icon, color)),
                    arrow: None,
                    text: &symbol.name,
                    detail: &(symbol.line + 1).to_string(),
                    selected: current == Some(*index),
                };
                if row.show(app, ui).clicked() {
                    target = Some(symbol.line);
                }
            }
        });
    if let Some(line) = target {
        app.go_to(id, line, 0);
    }
}

pub fn clipboard(app: &mut App, ui: &mut Ui) {
    if app.clipboard.is_empty() {
        super::super::muted(ui, t!("panel.no_clipboard"));
        return;
    }
    let mut chosen = None;
    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        for (index, entry) in app.clipboard.iter().enumerate() {
            let preview: String = entry
                .trim()
                .chars()
                .take(120)
                .map(|c| if c.is_control() { ' ' } else { c })
                .collect();
            let row = Row {
                depth: 0,
                icon: Some((Icon::Clipboard, app.theme.muted)),
                arrow: None,
                text: &preview,
                detail: "",
                selected: false,
            };
            if row.show(app, ui).clicked() {
                chosen = Some(index);
            }
        }
    });
    if let Some(text) = chosen.and_then(|i| app.clipboard.get(i).cloned()) {
        app.edit(|doc, pane| doc.paste(pane, &text));
        app.focus_editor = true;
    }
}

const BLOCKS: &[(&str, &[(u32, u32)])] = &[
    ("characters.latin", &[(0x21, 0x7E), (0xA1, 0x17F)]),
    (
        "characters.punctuation",
        &[(0x2010, 0x2027), (0x2030, 0x205E), (0x20A0, 0x20C0)],
    ),
    ("characters.arrows", &[(0x2190, 0x21FF), (0x27F5, 0x27FF)]),
    ("characters.math", &[(0x2200, 0x22FF), (0x2150, 0x218B)]),
    ("characters.boxes", &[(0x2500, 0x25FF)]),
    ("characters.symbols", &[(0x2600, 0x26FF), (0x2700, 0x27BF)]),
    ("characters.greek", &[(0x370, 0x3FF)]),
    ("characters.cyrillic", &[(0x400, 0x45F)]),
];

pub fn characters(app: &mut App, ui: &mut Ui) {
    let mut chosen = None;
    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        for (index, (name, ranges)) in BLOCKS.iter().enumerate() {
            eframe::egui::CollapsingHeader::new(bytepad_i18n::tr(name))
                .default_open(index == 0)
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
                        let all = ranges
                            .iter()
                            .flat_map(|(a, b)| *a..=*b)
                            .filter_map(char::from_u32);
                        for c in all {
                            let (rect, response) =
                                ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
                            if !ui.is_rect_visible(rect) {
                                continue;
                            }
                            if response.hovered() {
                                ui.painter().rect_filled(
                                    rect,
                                    theme::RADIUS_SMALL,
                                    app.theme.hover(),
                                );
                            }
                            ui.painter().rect_stroke(
                                rect,
                                theme::RADIUS_SMALL,
                                Stroke::new(1.0, app.theme.guide),
                                eframe::egui::StrokeKind::Inside,
                            );
                            ui.painter().text(
                                rect.center(),
                                Align2::CENTER_CENTER,
                                c,
                                FontId::proportional(15.0),
                                app.theme.text,
                            );
                            if response
                                .on_hover_text(format!("U+{:04X}  {}", c as u32, c as u32))
                                .clicked()
                            {
                                chosen = Some(c);
                            }
                        }
                    });
                });
        }
    });
    if let Some(c) = chosen {
        app.edit(|doc, pane| doc.insert(pane, c.encode_utf8(&mut [0; 4])));
    }
}
