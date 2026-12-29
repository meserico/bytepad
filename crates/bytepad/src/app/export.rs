use super::{App, Tone, jobs::Purpose};
use crate::{
    editor::highlight::Highlighter,
    ui::theme::{Theme, TokenStyle},
};
use bytepad_core::{document::Document, text};
use bytepad_syntax::{Span, Style};
use eframe::egui::Color32;
use std::fmt::Write;

fn escape(text: &str, out: &mut String) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
}

fn css(color: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", color.r(), color.g(), color.b())
}

fn rtf_escape(text: &str, out: &mut String) {
    for c in text.chars() {
        match c {
            '\\' | '{' | '}' => {
                out.push('\\');
                out.push(c);
            }
            '\t' => out.push_str("\\tab "),
            c if c.is_ascii() => out.push(c),
            c => {
                for unit in c.encode_utf16(&mut [0; 2]) {
                    let _ = write!(out, "\\u{}?", *unit as i16);
                }
            }
        }
    }
}

impl App {
    pub fn export_dialog(&mut self, purpose: Purpose, extension: &str) {
        let Some(open) = self.current() else { return };
        let name = format!("{}.{extension}", open.doc.title);
        self.jobs.pick(purpose, self.directory(), Some(name));
    }

    fn each_token(&self, mut line_start: impl FnMut(usize), mut token: impl FnMut(&str, Style)) {
        let Some(open) = self.current() else { return };
        let bytes = open.doc.text();
        let mut copy = Document::from_bytes(
            open.doc.id(),
            "",
            bytes.as_bytes(),
            Some(&bytepad_core::encoding::UTF_8),
        );
        let mut syntax = Highlighter::new(open.language().cloned(), &self.registry);
        syntax.sync(&mut copy);
        syntax.advance(copy.rope(), usize::MAX, None);
        let mut spans: Vec<Span> = Vec::new();
        for line in 0..copy.rope().len_lines() {
            line_start(line);
            let content = text::line_text(copy.rope(), line);
            syntax.spans(line, &content, &mut spans);
            let mut at = 0;
            for span in &spans {
                let (start, end) = (span.start as usize, span.end as usize);
                token(&content[at..start], Style::Default);
                token(&content[start..end], span.style);
                at = end;
            }
            token(&content[at..], Style::Default);
        }
    }

    pub fn export_html(&self, print: bool) -> String {
        let theme = Theme::load("paper", None);
        let theme = if print { &theme } else { &self.theme };
        let title = self
            .current()
            .map(|d| d.doc.title.clone())
            .unwrap_or_default();
        let body = std::cell::RefCell::new(String::new());
        self.each_token(
            |line| {
                if line > 0 {
                    body.borrow_mut().push('\n');
                }
            },
            |text, style| {
                if text.is_empty() {
                    return;
                }
                let mut out = body.borrow_mut();
                if style == Style::Default {
                    escape(text, &mut out);
                } else {
                    let _ = write!(out, "<span class=\"{}\">", style.key());
                    escape(text, &mut out);
                    out.push_str("</span>");
                }
            },
        );
        let mut styles = String::new();
        for style in Style::ALL {
            let TokenStyle {
                color,
                bold,
                italic,
                underline,
                ..
            } = theme.token(*style);
            let _ = write!(styles, ".{}{{color:{}", style.key(), css(color));
            styles.push_str(if bold { ";font-weight:700" } else { "" });
            styles.push_str(if italic { ";font-style:italic" } else { "" });
            styles.push_str(if underline {
                ";text-decoration:underline"
            } else {
                ""
            });
            styles.push_str("}\n");
        }
        let mut heading = String::new();
        escape(&title, &mut heading);
        let script = if print {
            "<script>addEventListener('load',()=>print())</script>\n"
        } else {
            ""
        };
        format!(
            "<!DOCTYPE html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n<title>{heading}</title>\n<style>\nbody{{background:{};color:{}}}\npre{{font:{}px/{} \"JetBrains Mono\",Consolas,Menlo,monospace;white-space:pre-wrap;tab-size:{}}}\n{styles}</style>\n{script}</head>\n<body>\n<pre>{}</pre>\n</body>\n</html>\n",
            css(theme.editor),
            css(theme.text),
            self.settings.font_size,
            self.settings.line_height,
            self.indent().width,
            body.into_inner(),
        )
    }

    pub fn export_rtf(&self) -> String {
        let mut colors = String::from("{\\colortbl;");
        for style in Style::ALL {
            let color = self.theme.token(*style).color;
            let _ = write!(
                colors,
                "\\red{}\\green{}\\blue{};",
                color.r(),
                color.g(),
                color.b()
            );
        }
        colors.push('}');
        let body = std::cell::RefCell::new(String::new());
        self.each_token(
            |line| {
                if line > 0 {
                    body.borrow_mut().push_str("\\line\n");
                }
            },
            |text, style| {
                if text.is_empty() {
                    return;
                }
                let mut out = body.borrow_mut();
                let token = self.theme.token(style);
                let _ = write!(out, "{{\\cf{}", style as usize + 1);
                out.push_str(if token.bold { "\\b" } else { "" });
                out.push_str(if token.italic { "\\i" } else { "" });
                out.push(' ');
                rtf_escape(text, &mut out);
                out.push('}');
            },
        );
        format!(
            "{{\\rtf1\\ansi\\deff0{{\\fonttbl{{\\f0\\fmodern JetBrains Mono;}}}}\n{colors}\n\\f0\\fs{}\n{}\n}}\n",
            (self.settings.font_size * 1.5) as u32,
            body.into_inner()
        )
    }

    pub fn print(&mut self) {
        let path = std::env::temp_dir().join(format!(
            "bytepad-print-{:x}.html",
            bytepad_core::lines::random_u64()
        ));
        let opened = crate::platform::write_private(&path, self.export_html(true).as_bytes())
            .and_then(|()| open::that_detached(&path));
        if let Err(error) = opened {
            self.toast(Tone::Error, error.to_string());
        }
    }
}
