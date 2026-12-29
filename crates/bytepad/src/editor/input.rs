use crate::settings::{DeleteStep, Step};
use bytepad_core::edit::Motion;
use eframe::egui::{Event, ImeEvent, Key, Modifiers};

#[derive(Clone, PartialEq, Debug)]
pub enum EditorEvent {
    Step(Step),
    VisualMove { rows: isize, extend: bool },
    ColumnMove { lines: isize, columns: isize },
    Scroll(isize),
    Escape,
    Cut,
    Copy,
    Preedit(String),
    AddCaret { down: bool },
}

pub fn translate(event: &Event, page: usize, wrap: bool) -> Option<EditorEvent> {
    match event {
        Event::Text(text) | Event::Ime(ImeEvent::Commit(text)) => {
            let text: String = text.chars().filter(|c| !c.is_control()).collect();
            (!text.is_empty()).then_some(EditorEvent::Step(Step::Type(text)))
        }
        Event::Ime(ImeEvent::Preedit { text, .. }) => Some(EditorEvent::Preedit(text.clone())),
        Event::Paste(text) | Event::MiddleClickPaste { text, .. } => {
            Some(EditorEvent::Step(Step::Paste(text.clone())))
        }
        Event::Cut => Some(EditorEvent::Cut),
        Event::Copy => Some(EditorEvent::Copy),
        Event::Key {
            key,
            pressed: true,
            modifiers,
            ..
        } => translate_key(*key, *modifiers, page, wrap),
        _ => None,
    }
}

fn translate_key(key: Key, modifiers: Modifiers, page: usize, wrap: bool) -> Option<EditorEvent> {
    let mac = cfg!(target_os = "macos");
    let extend = modifiers.shift;
    let word = if mac {
        modifiers.alt
    } else {
        modifiers.command
    };
    let line = mac && modifiers.command;
    let step = |motion| Some(EditorEvent::Step(Step::Move { motion, extend }));
    let delete = |step| Some(EditorEvent::Step(Step::Delete(step)));
    let arrow = match key {
        Key::ArrowUp => Some((-1, 0)),
        Key::ArrowDown => Some((1, 0)),
        Key::ArrowLeft => Some((0, -1)),
        Key::ArrowRight => Some((0, 1)),
        _ => None,
    };
    if let Some((lines, columns)) = arrow
        && modifiers.alt
        && modifiers.shift
        && !modifiers.command
    {
        return Some(EditorEvent::ColumnMove { lines, columns });
    }
    if let Some((lines @ (-1 | 1), 0)) = arrow
        && modifiers.alt
        && modifiers.command
    {
        return Some(EditorEvent::AddCaret { down: lines > 0 });
    }
    match key {
        Key::ArrowLeft if line => step(Motion::LineStart),
        Key::ArrowRight if line => step(Motion::LineEnd),
        Key::ArrowUp if line => step(Motion::DocumentStart),
        Key::ArrowDown if line => step(Motion::DocumentEnd),
        Key::ArrowLeft => step(if word { Motion::WordLeft } else { Motion::Left }),
        Key::ArrowRight => step(if word {
            Motion::WordRight
        } else {
            Motion::Right
        }),
        Key::ArrowUp if modifiers.command => Some(EditorEvent::Scroll(-1)),
        Key::ArrowDown if modifiers.command => Some(EditorEvent::Scroll(1)),
        Key::ArrowUp if wrap => Some(EditorEvent::VisualMove { rows: -1, extend }),
        Key::ArrowDown if wrap => Some(EditorEvent::VisualMove { rows: 1, extend }),
        Key::ArrowUp => step(Motion::Up),
        Key::ArrowDown => step(Motion::Down),
        Key::PageUp if modifiers.command => None,
        Key::PageDown if modifiers.command => None,
        Key::PageUp if wrap => Some(EditorEvent::VisualMove {
            rows: -(page as isize),
            extend,
        }),
        Key::PageDown if wrap => Some(EditorEvent::VisualMove {
            rows: page as isize,
            extend,
        }),
        Key::PageUp => step(Motion::PageUp),
        Key::PageDown => step(Motion::PageDown),
        Key::Home if modifiers.command => step(Motion::DocumentStart),
        Key::End if modifiers.command => step(Motion::DocumentEnd),
        Key::Home => step(Motion::LineStart),
        Key::End => step(Motion::LineEnd),
        Key::OpenBracket if modifiers.command => step(Motion::ParagraphUp),
        Key::CloseBracket if modifiers.command => step(Motion::ParagraphDown),
        Key::Backspace if modifiers.command && modifiers.shift || line => {
            delete(DeleteStep::ToLineStart)
        }
        Key::Delete if modifiers.command && modifiers.shift || line => {
            delete(DeleteStep::ToLineEnd)
        }
        Key::Backspace => delete(if word {
            DeleteStep::WordBackward
        } else {
            DeleteStep::Backward
        }),
        Key::Delete => delete(if word {
            DeleteStep::WordForward
        } else {
            DeleteStep::Forward
        }),
        Key::Enter if !modifiers.command && !modifiers.alt => {
            Some(EditorEvent::Step(Step::NewLine))
        }
        Key::Tab if !modifiers.command && !modifiers.alt => {
            Some(EditorEvent::Step(Step::Tab { back: extend }))
        }
        Key::Escape => Some(EditorEvent::Escape),
        _ => None,
    }
}
