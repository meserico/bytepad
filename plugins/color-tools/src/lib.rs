mod color;
mod names;
mod scan;
#[allow(dead_code)]
use bytepad_plugin::helpers as shared;

use bytepad_plugin::{
    Decorations, DocumentId, Edit, Editor, Error, Event, Plugin, Tone, Value, Widget, checked_value, register,
    selected_value,
};
use color::{Color, Format};
use scan::{Found, scan};
use shared::fits;

const PANEL: &str = "color";
const HIDDEN: &str = "hidden";
const LAST: &str = "format";
const MAX_COLORS: usize = 20_000;
const PAINT_COST: usize = 1000;
const CONVERT_COST: usize = 1200;
const STEP: f64 = 0.1;

#[derive(Default)]
struct ColorTools {
    visible: bool,
}

register!(ColorTools);

fn formats(capitals: bool) -> [Format; 5] {
    [
        Format::Hex { capitals },
        Format::Rgb,
        Format::Hsl,
        Format::Hwb,
        Format::Name,
    ]
}

impl Plugin for ColorTools {
    fn on_event(&mut self, event: Event, editor: &Editor) -> Result<(), Error> {
        match event {
            Event::Command { id } => match id.as_str() {
                "convert" => ask(editor),
                "toggle" => toggle(editor),
                _ if self.visible => {
                    self.visible = false;
                    editor.hide_panel(PANEL)
                }
                _ => {
                    self.visible = true;
                    show(editor)
                }
            },
            Event::Dialog { values, .. } => {
                let (index, capitals) = (selected_value(&values, "format"), checked_value(&values, "capitals"));
                editor.store_data(LAST, Some(format!("{index}{}", if capitals { "+" } else { "" })))?;
                convert(editor, formats(capitals)[index.min(4)])?;
                self.refresh(editor)
            }
            Event::Panel {
                widget,
                value: Value::Clicked,
                ..
            } => {
                let document = editor.active()?;
                if let Some(found) = at_caret(editor, document)?
                    && let Some((_, text)) = choices(&found).into_iter().find(|(id, _)| *id == widget)
                {
                    editor.replace(document, found.range, text)?;
                }
                self.refresh(editor)
            }
            Event::Startup { .. } => {
                for document in editor.documents()? {
                    paint(editor, document.id)?;
                }
                Ok(())
            }
            Event::DocumentOpened { document } => paint(editor, document),
            Event::DocumentActivated { document }
            | Event::LanguageChanged { document }
            | Event::TextChanged { document } => {
                paint(editor, document)?;
                if self.visible { show(editor) } else { Ok(()) }
            }
            Event::SelectionChanged { .. } if self.visible => show(editor),
            _ => Ok(()),
        }
    }
}

impl ColorTools {
    fn refresh(&self, editor: &Editor) -> Result<(), Error> {
        paint(editor, editor.active()?)?;
        if self.visible { show(editor) } else { Ok(()) }
    }
}

fn paint(editor: &Editor, document: DocumentId) -> Result<(), Error> {
    let info = editor.info(document)?;
    let mut decorations = Decorations::default();
    if shared::fits_live(info.length, PAINT_COST) && editor.load_data(HIDDEN)?.is_none() {
        let found = scan(&editor.text(document)?, &info.language, MAX_COLORS);
        decorations.colors = found.into_iter().map(|found| (found.range, found.color.rgb)).collect();
    }
    editor.decorate(document, decorations)
}

fn toggle(editor: &Editor) -> Result<(), Error> {
    let hidden = editor.load_data(HIDDEN)?.is_some();
    editor.store_data(HIDDEN, (!hidden).then(|| "yes".into()))?;
    for document in editor.documents()? {
        paint(editor, document.id)?;
    }
    Ok(())
}

fn at_caret(editor: &Editor, document: DocumentId) -> Result<Option<Found>, Error> {
    let caret = editor.selections(document)?.first().map_or(0, |s| s.caret);
    let info = editor.info(document)?;
    let line = editor.line_at(document, caret)?;
    let start = editor
        .line_start(document, line.saturating_sub(5))?
        .max(caret.saturating_sub(4000));
    let end = editor.line_start(document, line + 6)?.min(caret + 4000);
    let before = editor.slice(document, start..caret)?;
    let start = caret - before.len().min(caret);
    let text = before + &editor.slice(document, caret..end)?;
    let found = scan(&text, &info.language, MAX_COLORS).into_iter().map(|mut found| {
        found.range = found.range.start + start..found.range.end + start;
        found
    });
    let mut touching: Vec<Found> = found
        .filter(|f| f.range.start <= caret && caret <= f.range.end)
        .collect();
    Ok(touching.pop())
}

fn variants(color: Color) -> [(&'static str, Color); 3] {
    [
        ("lighter", color.lightened(STEP)),
        ("darker", color.lightened(-STEP)),
        ("complementary", color.complement()),
    ]
}

fn choices(found: &Found) -> Vec<(&'static str, String)> {
    let capitals = found.format == Format::Hex { capitals: true };
    let same = |color: Color| {
        color
            .write(found.format)
            .or_else(|| color.write(Format::Hex { capitals }))
    };
    let ids = ["hex", "rgb", "hsl", "hwb", "name"];
    let written = ids
        .into_iter()
        .zip(formats(capitals))
        .map(|(id, format)| (id, found.color.write(format)));
    let varied = variants(found.color).into_iter().map(|(id, color)| (id, same(color)));
    written
        .chain(varied)
        .filter_map(|(id, text)| Some((id, text?)))
        .collect()
}

fn show(editor: &Editor) -> Result<(), Error> {
    let title = editor.tr("name");
    let Some(found) = at_caret(editor, editor.active()?)? else {
        return editor.show_panel(PANEL, title, vec![Widget::Label(editor.tr("no_color"))]);
    };
    let mut same = Vec::new();
    let mut varied = Vec::new();
    for (id, text) in choices(&found) {
        let color: &[(&str, &dyn std::fmt::Display)] = &[("color", &text)];
        let (list, label) = match id {
            "lighter" => (&mut varied, editor.tr_with("lighter", color)),
            "darker" => (&mut varied, editor.tr_with("darker", color)),
            "complementary" => (&mut varied, editor.tr_with("complementary", color)),
            _ => (&mut same, text),
        };
        list.push(Widget::Button { id: id.into(), label });
    }
    let level = |ratio: f64| match ratio {
        7.0.. => "AAA".to_owned(),
        4.5.. => "AA".to_owned(),
        _ => editor.tr("low"),
    };
    let (white, black) = (found.color.contrast([255; 3]), found.color.contrast([0; 3]));
    let ratio = |value: f64| format!("{:.2}", (value * 100.0).floor() / 100.0);
    let mut widgets = vec![Widget::Heading(editor.tr("replace_with"))];
    widgets.extend(same);
    widgets.push(Widget::Heading(editor.tr("variants")));
    widgets.extend(varied);
    widgets.push(Widget::Heading(editor.tr("contrast")));
    let white: &[(&str, &dyn std::fmt::Display)] = &[("ratio", &ratio(white)), ("level", &level(white))];
    let black: &[(&str, &dyn std::fmt::Display)] = &[("ratio", &ratio(black)), ("level", &level(black))];
    widgets.push(Widget::Label(editor.tr_with("white", white)));
    widgets.push(Widget::Label(editor.tr_with("black", black)));
    editor.show_panel(PANEL, title, widgets)
}

fn ask(editor: &Editor) -> Result<(), Error> {
    let last = editor.load_data(LAST)?.unwrap_or_default();
    let options = ["#rrggbb", "rgb()", "hsl()", "hwb()"].map(String::from);
    let widgets = vec![
        Widget::Choice {
            id: "format".into(),
            label: editor.tr("format"),
            options: options.into_iter().chain([editor.tr("color_name")]).collect(),
            selected: last.trim_end_matches('+').parse::<usize>().unwrap_or(0).min(4),
        },
        Widget::Checkbox {
            id: "capitals".into(),
            label: editor.tr("capitals"),
            value: last.ends_with('+'),
        },
    ];
    editor.show_dialog("convert", editor.tr("title"), editor.tr("run"), widgets)
}

fn convert(editor: &Editor, format: Format) -> Result<(), Error> {
    let document = editor.active()?;
    let info = editor.info(document)?;
    if !fits(info.length, CONVERT_COST) {
        return Err(editor.error("too_large"));
    }
    let mut ranges: Vec<_> = editor.selections(document)?.iter().map(|s| s.range()).collect();
    ranges.retain(|range| !range.is_empty());
    let text = editor.text(document)?;
    let mut found = scan(&text, &info.language, usize::MAX);
    if !ranges.is_empty() {
        let mut next = 0;
        ranges.sort_by_key(|range| range.start);
        found.retain(|found| {
            while ranges.get(next).is_some_and(|range| range.end < found.range.end) {
                next += 1;
            }
            ranges.get(next).is_some_and(|range| range.start <= found.range.start)
        });
    }
    if found.is_empty() {
        return Err(editor.error("nothing"));
    }
    let changes = found.into_iter().filter_map(|found| {
        let new = found.color.write(format)?;
        (new != text[found.range.clone()]).then_some(Edit {
            range: found.range,
            text: new,
        })
    });
    let edits: Vec<Edit> = changes.collect();
    let count = edits.len();
    if count > 0 {
        editor.edit(document, edits)?;
    }
    editor.notify(editor.tr_with("converted", &[("count", &count)]), Tone::Success)
}
