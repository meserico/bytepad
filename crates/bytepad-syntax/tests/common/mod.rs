#![allow(dead_code)]

use bytepad_syntax::{LanguageDef, LanguageRegistry, Lexer, LineResult, Span, StateId, Style};

pub struct Line {
    pub text: String,
    pub spans: Vec<Span>,
    pub result: LineResult,
}

impl Line {
    pub fn style_of(&self, fragment: &str) -> Style {
        let start = self
            .text
            .find(fragment)
            .unwrap_or_else(|| panic!("`{fragment}` is not in `{}`", self.text));
        self.style_at(start)
    }

    pub fn style_at(&self, at: usize) -> Style {
        let found = self
            .spans
            .iter()
            .find(|span| (span.start as usize) <= at && at < span.end as usize);
        found.map_or(Style::Default, |span| span.style)
    }
}

pub fn check_spans(text: &str, spans: &[Span], context: &str) {
    let mut last = 0;
    for span in spans {
        let (start, end) = (span.start as usize, span.end as usize);
        assert!(
            last <= start && start < end && end <= text.len(),
            "{context}: {text:?} {spans:?}"
        );
        assert!(
            text.is_char_boundary(start) && text.is_char_boundary(end),
            "{context}: {text:?}"
        );
        assert_ne!(span.style, Style::Default, "{context}: {text:?}");
        last = end;
    }
}

pub fn lex_with(registry: &LanguageRegistry, id: &str, source: &str) -> Vec<Line> {
    let language = registry
        .get(id)
        .unwrap_or_else(|| panic!("no language `{id}`"));
    let mut lexer = Lexer::new(language, registry);
    let mut state = StateId::default();
    source
        .split('\n')
        .map(|text| {
            let mut spans = Vec::new();
            let result = lexer.line(text, state, &mut spans);
            check_spans(text, &spans, id);
            state = result.state;
            Line {
                text: text.to_owned(),
                spans,
                result,
            }
        })
        .collect()
}

pub fn lex(id: &str, source: &str) -> Vec<Line> {
    lex_with(&LanguageRegistry::new(), id, source)
}

pub fn lex_user(definition: LanguageDef, source: &str) -> Vec<Line> {
    let registry = LanguageRegistry::new();
    let id = definition.id.clone();
    registry.add_user(definition).unwrap();
    lex_with(&registry, &id, source)
}

pub fn folds(lines: &[Line]) -> Vec<(i32, i32)> {
    lines
        .iter()
        .map(|line| (line.result.fold_delta, line.result.fold_min))
        .collect()
}

pub fn depth(lines: &[Line]) -> i32 {
    lines.iter().map(|line| line.result.fold_delta).sum()
}
