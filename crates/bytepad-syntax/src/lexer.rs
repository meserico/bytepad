use std::collections::HashMap;
use std::sync::Arc;

use regex::Regex;

use crate::frame::{Frame, Nest, State};
use crate::language::{
    Action, Fold, NUMBER_PREFIX, TokenKind, WORD, WORD_START, comment_position_allows,
    is_line_start,
};
use crate::pattern::{self, Found};
use crate::{Language, LanguageRegistry, Span, Style, markup};

const MAX_DEPTH: usize = 24;
const MAX_NESTING: u16 = 250;
const RULE_WINDOW: usize = 32 * 1024;
const NEVER: usize = usize::MAX;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct StateId(pub u32);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LineResult {
    pub state: StateId,
    pub fold_delta: i32,
    pub fold_min: i32,
}

pub struct Lexer {
    registry: LanguageRegistry,
    languages: Vec<Arc<Language>>,
    names: HashMap<Box<str>, Option<u16>>,
    closers: Vec<(Box<str>, Option<Regex>)>,
    states: Vec<Arc<State>>,
    interned: HashMap<Arc<State>, u32>,
}

impl Lexer {
    pub fn new(language: Arc<Language>, registry: &LanguageRegistry) -> Self {
        let start = Arc::new(State::default());
        Self {
            registry: registry.clone(),
            languages: vec![language],
            names: HashMap::new(),
            closers: Vec::new(),
            states: vec![Arc::clone(&start)],
            interned: HashMap::from([(start, 0)]),
        }
    }

    pub fn language(&self) -> &Arc<Language> {
        &self.languages[0]
    }

    pub fn line(&mut self, text: &str, entry: StateId, spans: &mut Vec<Span>) -> LineResult {
        spans.clear();
        let known = self.states.get(entry.0 as usize);
        let before = Arc::clone(known.unwrap_or(&self.states[0]));
        let mut cursor = Cursor::new(self, text, spans, &before);
        cursor.run_line();
        let after = State {
            sections: cursor.sections,
            frames: std::mem::take(&mut cursor.stack),
        };
        let (fold_delta, fold_min) = (cursor.level, cursor.lowest);
        let state = if after == *before && known_index(self, entry) {
            entry
        } else {
            self.intern(after)
        };
        LineResult {
            state,
            fold_delta,
            fold_min,
        }
    }

    fn intern(&mut self, state: State) -> StateId {
        if let Some(id) = self.interned.get(&state) {
            return StateId(*id);
        }
        let id = self.states.len() as u32;
        let state = Arc::new(state);
        self.states.push(Arc::clone(&state));
        self.interned.insert(state, id);
        StateId(id)
    }

    pub(crate) fn resolve(&mut self, name: &str) -> Option<u16> {
        if let Some(found) = self.names.get(name) {
            return *found;
        }
        let language = if name.is_empty() {
            Some(self.registry.plain())
        } else {
            self.registry.get_by_alias(name)
        };
        let index = language.map(|language| {
            let known = self
                .languages
                .iter()
                .position(|other| Arc::ptr_eq(other, &language));
            known.unwrap_or_else(|| {
                self.languages.push(language);
                self.languages.len() - 1
            }) as u16
        });
        self.names.insert(name.into(), index);
        index
    }

    pub(crate) fn closer(&mut self, source: String, case_sensitive: bool) -> u16 {
        let known = self
            .closers
            .iter()
            .position(|(other, _)| **other == *source);
        known.unwrap_or_else(|| {
            let regex = pattern::single(&source, case_sensitive).ok();
            self.closers.push((source.into(), regex));
            self.closers.len() - 1
        }) as u16
    }
}

fn known_index(lexer: &Lexer, entry: StateId) -> bool {
    (entry.0 as usize) < lexer.states.len()
}

#[derive(Clone, Copy)]
struct Upcoming {
    language: u16,
    region: u16,
    limit: usize,
    start: usize,
}

const UNKNOWN: Upcoming = Upcoming {
    language: u16::MAX,
    region: u16::MAX,
    limit: 0,
    start: 0,
};

pub(crate) struct Cursor<'a> {
    pub lexer: &'a mut Lexer,
    pub text: &'a str,
    pub pos: usize,
    pub stack: Vec<Frame>,
    pub relimit: bool,
    spans: &'a mut Vec<Span>,
    sections: u32,
    level: i32,
    lowest: i32,
    pending: Vec<Frame>,
    operand: bool,
    expected: Option<Style>,
    continued: bool,
    fuel: usize,
    next_rule: Upcoming,
    next_inner: Upcoming,
}

impl<'a> Cursor<'a> {
    fn new(lexer: &'a mut Lexer, text: &'a str, spans: &'a mut Vec<Span>, state: &State) -> Self {
        Self {
            lexer,
            text,
            pos: 0,
            stack: state.frames.clone(),
            relimit: false,
            spans,
            sections: state.sections,
            level: 0,
            lowest: 0,
            pending: Vec::new(),
            operand: false,
            expected: None,
            continued: false,
            fuel: text.len() * 8 + 64,
            next_rule: UNKNOWN,
            next_inner: UNKNOWN,
        }
    }

    pub fn language(&self, index: u16) -> Arc<Language> {
        Arc::clone(&self.lexer.languages[usize::from(index)])
    }

    pub fn byte(&self) -> u8 {
        self.text.as_bytes()[self.pos]
    }

    pub fn emit(&mut self, start: usize, end: usize, style: Style) {
        if start >= end || style == Style::Default {
            return;
        }
        let (start, end) = (start as u32, end as u32);
        match self.spans.last_mut() {
            Some(last) if last.end == start && last.style == style => last.end = end,
            _ => self.spans.push(Span { start, end, style }),
        }
    }

    pub fn advance(&mut self, end: usize, style: Style) {
        self.emit(self.pos, end, style);
        self.pos = end;
    }

    pub fn fold(&mut self, fold: Fold) {
        if fold != Fold::Open {
            self.level -= 1;
            self.lowest = self.lowest.min(self.level);
        }
        if fold != Fold::Close {
            self.level += 1;
        }
    }

    pub fn has_room(&self) -> bool {
        self.stack.len() < MAX_DEPTH
    }

    fn burn(&mut self) -> bool {
        self.fuel = self.fuel.saturating_sub(1);
        self.fuel > 0
    }

    fn ground_language(&self) -> Option<u16> {
        match self.stack.last() {
            None => Some(0),
            Some(Frame::Embed { language, .. } | Frame::Braces { language, .. }) => Some(*language),
            Some(_) => None,
        }
    }

    fn run_line(&mut self) {
        self.fold_whole_line();
        while self.burn() {
            self.relimit = false;
            let embed = self
                .stack
                .iter()
                .rposition(|frame| matches!(frame, Frame::Embed { .. }));
            let close = embed.and_then(|index| self.find_closer(index));
            let template = self.find_template(embed);
            let close_start = close.map_or(NEVER, |(start, _)| start);
            let open_start = template.as_ref().map_or(NEVER, |(_, found)| found.start);
            let limit = self.text.len().min(close_start).min(open_start);
            self.run(limit);
            if self.relimit {
                continue;
            }
            if self.pos < limit {
                break;
            }
            match (embed, close, template) {
                (Some(index), Some((start, end)), _) if start == limit => {
                    self.leave_embed(index, end);
                }
                (_, _, Some((host, found))) if found.start == limit => {
                    let language = self.language(host);
                    let index = language.template_indices[found.which];
                    if !self.open_embed(host, index, &found) {
                        self.advance(found.end, Style::Preprocessor);
                    }
                }
                _ => break,
            }
        }
        self.finish();
    }

    fn fold_whole_line(&mut self) {
        let Some(index) = self.ground_language() else {
            return;
        };
        let language = self.language(index);
        if self.stack.is_empty()
            && let Some(found) = language
                .sections
                .as_ref()
                .and_then(|set| set.find(self.text, 0))
        {
            let section = &language.definition().fold.sections[found.which];
            let matched = found.groups.first().copied().flatten();
            let level = match matched {
                Some((start, end)) if section.level_from_match => (end - start) as u32,
                _ => section.level,
            };
            self.enter_section(level.min(31));
        }
        let matches = |set: &Option<pattern::PatternSet>| {
            set.as_ref().is_some_and(|set| set.is_match(self.text))
        };
        let (closes, opens) = (matches(&language.line_close), matches(&language.line_open));
        if closes {
            self.fold(Fold::Close);
        }
        if opens {
            self.fold(Fold::Open);
        }
    }

    fn enter_section(&mut self, level: u32) {
        let closed = self.sections >> level;
        for _ in 0..closed.count_ones() {
            self.fold(Fold::Close);
        }
        self.sections = self.sections & ((1 << level) - 1) | 1 << level;
        self.fold(Fold::Open);
    }

    fn find_closer(&self, index: usize) -> Option<(usize, usize)> {
        let Frame::Embed { closer, .. } = self.stack[index] else {
            return None;
        };
        let regex = self.lexer.closers[usize::from(closer)].1.as_ref()?;
        regex
            .find_at(self.text, self.pos)
            .map(|found| (found.start(), found.end()))
    }

    fn find_template(&self, embed: Option<usize>) -> Option<(u16, Found)> {
        if let Some(Frame::Embed { host, index, .. }) = embed.map(|index| &self.stack[index]) {
            let host = &self.lexer.languages[usize::from(*host)];
            if host.definition().embedded[usize::from(*index)].anywhere {
                return None;
            }
        }
        let embedded = self.stack.iter().filter_map(|frame| match frame {
            Frame::Embed { language, .. } => Some(*language),
            _ => None,
        });
        let (start, host) = std::iter::once(0)
            .chain(embedded)
            .filter_map(|host| {
                let set = self.lexer.languages[usize::from(host)].templates.as_ref()?;
                Some((set.start(self.text, self.pos)?, host))
            })
            .min()?;
        let set = self.lexer.languages[usize::from(host)].templates.as_ref()?;
        let found = set.find(self.text, start)?;
        (found.end > found.start).then_some((host, found))
    }

    fn leave_embed(&mut self, index: usize, end: usize) {
        let Frame::Embed {
            host, index: embed, ..
        } = self.stack[index]
        else {
            return;
        };
        let host = self.language(host);
        let definition = &host.definition().embedded[usize::from(embed)];
        self.stack.truncate(index);
        self.pending.clear();
        if definition.fold {
            self.fold(Fold::Close);
        }
        if definition.tag.is_empty() {
            self.advance(end, definition.style);
        }
        self.operand = true;
    }

    pub fn open_embed(&mut self, host: u16, index: u16, found: &Found) -> bool {
        if !self.has_room() || found.end <= self.pos {
            return false;
        }
        let owner = self.language(host);
        let definition = &owner.definition().embedded[usize::from(index)];
        let name = found.expand(&definition.language, self.text, false);
        let language = self
            .lexer
            .resolve(&name)
            .or_else(|| self.lexer.resolve(""))
            .unwrap_or(0);
        self.advance(found.end, definition.style);
        if definition.balanced {
            self.stack.push(Frame::Braces {
                language,
                nest: Nest::Embed { host, index },
                depth: 0,
            });
        } else {
            let close = found.expand(&definition.close, self.text, true);
            self.push_embed(host, index, language, close);
        }
        if definition.fold {
            self.fold(Fold::Open);
        }
        self.operand = false;
        true
    }

    pub fn push_embed(&mut self, host: u16, index: u16, language: u16, close: String) {
        let case_sensitive = self.language(host).definition().case_sensitive;
        let closer = self.lexer.closer(close, case_sensitive);
        self.stack.push(Frame::Embed {
            host,
            index,
            language,
            closer,
        });
        self.relimit = true;
    }

    fn run(&mut self, limit: usize) {
        while self.pos < limit && !self.relimit && self.burn() {
            match self.stack.last() {
                Some(Frame::Region { .. }) => self.region(limit),
                Some(Frame::Tag(_)) => markup::tag(self, limit),
                Some(Frame::Quote { language, quote }) => {
                    markup::quoted(self, *language, *quote, limit);
                }
                _ => self.ground(limit),
            }
        }
    }

    fn finish(&mut self) {
        let mut cut = None;
        for (index, frame) in self.stack.iter().enumerate().rev() {
            match frame {
                Frame::Embed { .. } => break,
                Frame::Region {
                    language, region, ..
                } => {
                    let language = &self.lexer.languages[usize::from(*language)];
                    let keeps = self.continued && index + 1 == self.stack.len();
                    if !language.regions[usize::from(*region)].multiline && !keeps {
                        cut = Some(index);
                    }
                }
                _ => {}
            }
        }
        if let Some(cut) = cut {
            self.stack.truncate(cut);
        }
        self.stack.append(&mut self.pending);
    }

    fn ground(&mut self, limit: usize) {
        let Some(index) = self.ground_language() else {
            return;
        };
        let language = self.language(index);
        if language.plain && !matches!(self.stack.last(), Some(Frame::Braces { .. })) {
            let style = self.body_style();
            self.advance(limit, style);
            return;
        }
        let depth = self.stack.len();
        while self.pos < limit {
            if self.apply_rule(&language, index, limit) {
                if self.stack.len() != depth || self.relimit {
                    return;
                }
                continue;
            }
            let byte = self.byte();
            if matches!(byte, b' ' | b'\t') {
                self.pos += 1;
                continue;
            }
            if self.leave_braces(byte, limit) {
                return;
            }
            let markup = language.definition().markup;
            if markup && markup::text(self, &language, index, limit) {
                if self.stack.len() != depth {
                    return;
                }
                continue;
            }
            if language.digit_words && self.is_digit_word(&language, limit) {
                self.word(&language, markup, limit);
                continue;
            }
            if !markup && self.number(&language, byte, limit) {
                continue;
            }
            if self.token(&language, index, limit) {
                if self.stack.len() != depth {
                    return;
                }
                continue;
            }
            if byte >= 128 || language.class(byte) & (WORD | WORD_START) != 0 {
                self.word(&language, markup, limit);
                continue;
            }
            self.pos += 1;
            self.operand = false;
        }
    }

    fn body_style(&self) -> Style {
        match self.stack.last() {
            Some(Frame::Embed { host, index, .. }) => {
                let host = &self.lexer.languages[usize::from(*host)];
                host.definition().embedded[usize::from(*index)].body_style
            }
            _ => Style::Default,
        }
    }

    fn window(&self, limit: usize) -> usize {
        let mut end = limit.min(RULE_WINDOW);
        while !self.text.is_char_boundary(end) {
            end -= 1;
        }
        end
    }

    fn next_char(&self, at: usize) -> usize {
        self.text[at..]
            .chars()
            .next()
            .map_or(at + 1, |c| at + c.len_utf8())
    }

    pub fn apply_rule(&mut self, language: &Language, index: u16, limit: usize) -> bool {
        let Some(rules) = &language.rules else {
            return false;
        };
        let cached = self.next_rule;
        let valid = cached.language == index && cached.limit == limit && cached.start >= self.pos;
        let window = self.window(limit);
        if !valid {
            let start = (self.pos <= window)
                .then(|| rules.start(&self.text[..window], self.pos))
                .flatten();
            self.next_rule = Upcoming {
                language: index,
                region: 0,
                limit,
                start: start.unwrap_or(NEVER),
            };
        }
        if self.next_rule.start != self.pos {
            return false;
        }
        let applied = rules
            .find(&self.text[..window], self.pos)
            .is_some_and(|found| found.end > self.pos && self.apply(language, index, &found));
        if !applied {
            let next = self.next_char(self.pos);
            let start = (next <= window)
                .then(|| rules.start(&self.text[..window], next))
                .flatten();
            self.next_rule.start = start.unwrap_or(NEVER);
        }
        applied
    }

    fn apply(&mut self, language: &Language, index: u16, found: &Found) -> bool {
        match language.actions[found.which] {
            Action::Embed(embed) => self.open_embed(index, embed, found),
            Action::Region(region) => {
                let definition = &language.regions[usize::from(region)];
                if definition.line_start && !is_line_start(self.text, self.pos) {
                    return false;
                }
                let close = definition
                    .dynamic
                    .then(|| Arc::from(found.expand(&definition.close, self.text, false)));
                self.open_region(language, index, region, found.end, close);
                true
            }
            Action::Rule(rule) => {
                let rule = &language.definition().rules[usize::from(rule)];
                if rule.expression_start && self.operand {
                    return false;
                }
                let Some(last) = self.style_groups(rule, found) else {
                    return false;
                };
                self.expected = None;
                self.operand = !matches!(
                    last,
                    Style::Keyword | Style::Keyword2 | Style::Operator | Style::Preprocessor
                );
                true
            }
        }
    }

    fn style_groups(&mut self, rule: &crate::RuleDef, found: &Found) -> Option<Style> {
        let end = if rule.lookahead {
            found.groups.iter().flatten().map(|(_, end)| *end).max()?
        } else {
            found.end
        };
        if end <= self.pos {
            return None;
        }
        let mut last = rule.style;
        for (group, style) in found.groups.iter().zip(&rule.styles) {
            let Some((start, group_end)) = *group else {
                continue;
            };
            if start < self.pos || group_end <= start {
                continue;
            }
            self.advance(start, rule.style);
            self.advance(group_end, *style);
            last = *style;
        }
        if self.pos < end {
            self.advance(end, rule.style);
        }
        Some(last)
    }

    fn open_region(
        &mut self,
        language: &Language,
        index: u16,
        region: u16,
        end: usize,
        close: Option<Arc<str>>,
    ) {
        let definition = &language.regions[usize::from(region)];
        self.expected = None;
        let style = if definition.heredoc {
            Style::Label
        } else {
            definition.style
        };
        self.advance(end, style);
        if !self.has_room() {
            return;
        }
        let frame = Frame::Region {
            language: index,
            region,
            depth: 1,
            close,
        };
        if definition.heredoc {
            self.operand = true;
            if self.pending.len() < MAX_DEPTH {
                self.pending.insert(0, frame);
            }
            return;
        }
        if definition.fold {
            self.fold(Fold::Open);
        }
        self.stack.push(frame);
    }

    fn braces(&self) -> Option<(u8, Box<str>, Style, u16)> {
        let Some(Frame::Braces { nest, depth, .. }) = self.stack.last() else {
            return None;
        };
        let (open, close, style) = match *nest {
            Nest::Interpolation {
                language,
                region,
                index,
            } => {
                let language = &self.lexer.languages[usize::from(language)];
                let region = &language.regions[usize::from(region)];
                let (open, close) = &region.interpolation[usize::from(index)];
                (open.clone(), close.clone(), Style::Escape)
            }
            Nest::Embed { host, index } => {
                let host = self.lexer.languages[usize::from(host)].definition();
                let embed = &host.embedded[usize::from(index)];
                (
                    embed.open.as_str().into(),
                    embed.close.as_str().into(),
                    embed.style,
                )
            }
        };
        let opener = match close.bytes().next() {
            Some(b'}') => b'{',
            Some(b')') => b'(',
            Some(b']') => b'[',
            _ => open.bytes().last().unwrap_or(0),
        };
        Some((opener, close, style, *depth))
    }

    fn leave_braces(&mut self, byte: u8, limit: usize) -> bool {
        if !matches!(self.stack.last(), Some(Frame::Braces { .. })) {
            return false;
        }
        let Some((opener, close, style, depth)) = self.braces() else {
            return false;
        };
        let closer = close.bytes().next();
        if depth == 0 && self.text[self.pos..limit].starts_with(&*close) {
            self.advance(self.pos + close.len().max(1), style);
            self.stack.pop();
            self.operand = true;
            return true;
        }
        let updated = if byte == opener && depth < MAX_NESTING {
            depth + 1
        } else if Some(byte) == closer {
            depth.saturating_sub(1)
        } else {
            depth
        };
        if let Some(Frame::Braces { depth, .. }) = self.stack.last_mut() {
            *depth = updated;
        }
        false
    }

    fn follows_dot(&self) -> bool {
        self.pos > 0 && self.text.as_bytes()[self.pos - 1] == b'.'
    }

    fn number(&mut self, language: &Language, byte: u8, limit: usize) -> bool {
        if !language.numbers {
            return false;
        }
        let rest = &self.text.as_bytes()[self.pos..limit];
        let definition = &language.definition().numbers;
        let follows = |index: usize| rest.get(index).is_some_and(u8::is_ascii_digit);
        let is_prefix = language.class(byte) & NUMBER_PREFIX != 0;
        if !byte.is_ascii_digit()
            && !is_prefix
            && !(byte == b'.' && definition.leading_dot && follows(1) && !self.follows_dot())
        {
            return false;
        }
        let separator = |byte: u8| definition.separators.as_bytes().contains(&byte);
        let body = |mut at: usize| {
            while let Some(byte) = rest.get(at) {
                let joined =
                    separator(*byte) && rest.get(at + 1).is_some_and(u8::is_ascii_alphanumeric);
                if !byte.is_ascii_alphanumeric() && *byte != b'_' && !joined {
                    break;
                }
                at += 1;
            }
            at
        };
        let prefixed = definition.prefixes.iter().find(|prefix| {
            let length = prefix.len();
            rest.len() > length
                && rest[..length].eq_ignore_ascii_case(prefix.as_bytes())
                && rest[length].is_ascii_hexdigit()
        });
        let end = if let Some(prefix) = prefixed {
            body(prefix.len())
        } else if is_prefix && !byte.is_ascii_digit() {
            return false;
        } else {
            let digits = |mut at: usize| {
                while follows(at)
                    || (rest.get(at).is_some_and(|b| separator(*b)) && follows(at + 1))
                {
                    at += 1;
                }
                at
            };
            let mut at = digits(0);
            if rest.get(at) == Some(&b'.')
                && !rest.get(at + 1).is_some_and(|byte| {
                    *byte == b'.' || *byte == b'_' || byte.is_ascii_alphabetic()
                })
            {
                at = digits(at + 1);
            }
            let signed = usize::from(matches!(rest.get(at + 1), Some(b'+' | b'-')));
            if matches!(rest.get(at), Some(b'e' | b'E')) && follows(at + 1 + signed) {
                at = digits(at + 1 + signed);
            }
            body(at)
        };
        self.expected = None;
        self.operand = true;
        self.advance(self.pos + end, Style::Number);
        true
    }

    fn token(&mut self, language: &Language, index: u16, limit: usize) -> bool {
        let rest = &self.text[self.pos..limit];
        for token in language.tokens_at(rest.as_bytes()[0]) {
            if !language.token_matches(&token.text, rest) {
                continue;
            }
            let end = self.pos + token.text.len();
            let is_wordy = |byte: Option<&u8>| byte.is_some_and(u8::is_ascii_alphanumeric);
            let next = self.text.as_bytes()[..limit].get(end);
            if is_wordy(token.text.as_bytes().last()) && is_wordy(next) {
                continue;
            }
            match token.kind {
                TokenKind::LineComment | TokenKind::DocComment => {
                    let position = language.definition().line_comment_position;
                    if !comment_position_allows(position, self.text, self.pos) {
                        continue;
                    }
                    let documented = token.kind == TokenKind::DocComment;
                    let style = if documented {
                        Style::DocComment
                    } else {
                        Style::Comment
                    };
                    self.advance(limit, style);
                    return true;
                }
                TokenKind::Region(region) => {
                    let line_start = language.regions[usize::from(region)].line_start;
                    if line_start && !is_line_start(self.text, self.pos) {
                        continue;
                    }
                    self.open_region(language, index, region, end, None);
                }
                TokenKind::Operator => self.advance(end, Style::Operator),
                TokenKind::Plain => self.pos = end,
            }
            if let Some(fold) = token.fold {
                self.fold(fold);
            }
            self.expected = None;
            self.operand = matches!(&*token.text, ")" | "]");
            return true;
        }
        false
    }

    fn word_end(&self, language: &Language, from: usize, limit: usize) -> usize {
        let bytes = self.text.as_bytes();
        let mut end = from;
        while end < limit {
            let byte = bytes[end];
            if byte < 128 {
                if language.class(byte) & WORD == 0 {
                    break;
                }
                end += 1;
                continue;
            }
            let Some(c) = self.text[end..]
                .chars()
                .next()
                .filter(|c| c.is_alphanumeric())
            else {
                break;
            };
            end += c.len_utf8();
        }
        end
    }

    fn is_digit_word(&self, language: &Language, limit: usize) -> bool {
        if !matches!(self.byte(), b'.' | b'0'..=b'9') {
            return false;
        }
        let end = self.word_end(language, self.pos + 1, limit);
        language.word(&self.text[self.pos..end]).is_some()
    }

    fn word(&mut self, language: &Language, markup: bool, limit: usize) {
        let start = self.pos;
        let first = self.next_char(start);
        let is_symbol = !self.text[start..first].starts_with(char::is_alphanumeric);
        if self.byte() >= 128 && is_symbol {
            self.pos = first;
            return;
        }
        let end = self.word_end(language, first, limit);
        if markup {
            self.pos = end;
            return;
        }
        let bytes = self.text.as_bytes();
        let definition = language.definition();
        let is_member = start > 0
            && definition
                .member_access
                .as_bytes()
                .contains(&bytes[start - 1])
            && !(start > 1 && bytes[start - 2] == bytes[start - 1]);
        let text = &self.text[start..end];
        let known = if is_member { None } else { language.word(text) }.unwrap_or_default();
        if let Some(fold) = known.fold {
            self.fold(fold);
        }
        let expected = self.expected.take();
        self.operand = true;
        let style = if let Some(style) = known.style {
            self.expected = known.next;
            self.operand = !matches!(style, Style::Keyword | Style::Keyword2 | Style::Operator);
            style
        } else if let Some(style) = expected {
            style
        } else if definition.calls && bytes[..limit].get(end) == Some(&b'(') {
            Style::Function
        } else if definition.case_styles && text.as_bytes()[0].is_ascii_uppercase() {
            let shouted = text.len() > 1 && !text.bytes().any(|byte| byte.is_ascii_lowercase());
            if shouted {
                Style::Constant
            } else {
                Style::Type
            }
        } else {
            Style::Default
        };
        self.advance(end, style);
    }

    fn region(&mut self, limit: usize) {
        let Some(Frame::Region {
            language: index,
            region: region_index,
            depth,
            close,
        }) = self.stack.last().cloned()
        else {
            return;
        };
        let language = self.language(index);
        let region = &language.regions[usize::from(region_index)];
        let close: &str = close.as_deref().unwrap_or(&region.close);
        if region.heredoc
            && self.pos == 0
            && let Some(end) = heredoc_end(&self.text[..limit], close)
        {
            self.advance(end, Style::Label);
            self.stack.pop();
            return;
        }
        let first = close.bytes().next();
        let mut depth = depth;
        let mut from = self.pos;
        while self.pos < limit {
            if region.inner.is_some()
                && self.inner(&language, index, region_index, &mut from, limit)
            {
                continue;
            }
            let byte = self.byte();
            if !region.stops.contains(byte) && Some(byte) != first {
                self.pos += 1;
                continue;
            }
            let rest = &self.text[self.pos..limit];
            let interpolation = region
                .interpolation
                .iter()
                .position(|(open, _)| rest.starts_with(&**open))
                .filter(|_| self.has_room());
            if let Some(found) = interpolation {
                self.emit(from, self.pos, region.style);
                self.advance(
                    self.pos + region.interpolation[found].0.len(),
                    Style::Escape,
                );
                self.store_depth(depth);
                self.stack.push(Frame::Braces {
                    language: index,
                    nest: Nest::Interpolation {
                        language: index,
                        region: region_index,
                        index: found as u16,
                    },
                    depth: 0,
                });
                self.operand = false;
                return;
            }
            if !region.escape.is_empty() && rest.starts_with(&*region.escape) {
                let length = escape_length(rest, region.escape.len());
                self.continued = length == region.escape.len() && limit == self.text.len();
                self.emit(from, self.pos, region.style);
                self.advance(self.pos + length, Style::Escape);
                from = self.pos;
                continue;
            }
            if !region.heredoc && !close.is_empty() && rest.starts_with(close) {
                if region.doubled && rest[close.len()..].starts_with(close) {
                    self.emit(from, self.pos, region.style);
                    self.advance(self.pos + close.len() * 2, Style::Escape);
                    from = self.pos;
                    continue;
                }
                if !region.line_start || is_line_start(self.text, self.pos) {
                    self.pos += close.len();
                    if depth > 1 {
                        depth -= 1;
                        continue;
                    }
                    self.emit(from, self.pos, region.style);
                    self.stack.pop();
                    if region.fold {
                        self.fold(Fold::Close);
                    }
                    self.operand |= region.definition.is_some();
                    return;
                }
            }
            if region.nested && rest.starts_with(&*region.open) {
                depth = (depth + 1).min(MAX_NESTING);
                self.pos += region.open.len();
                continue;
            }
            self.pos += 1;
        }
        self.emit(from, self.pos, region.style);
        self.store_depth(depth);
    }

    fn store_depth(&mut self, value: u16) {
        if let Some(Frame::Region { depth, .. }) = self.stack.last_mut() {
            *depth = value;
        }
    }

    fn inner(
        &mut self,
        language: &Language,
        index: u16,
        region_index: u16,
        from: &mut usize,
        limit: usize,
    ) -> bool {
        let region = &language.regions[usize::from(region_index)];
        let (Some(rules), Some(definition)) = (&region.inner, region.definition) else {
            return false;
        };
        let cached = self.next_inner;
        let valid = cached.language == index
            && cached.region == region_index
            && cached.limit == limit
            && cached.start >= self.pos;
        let window = self.window(limit);
        if !valid {
            let start = (self.pos <= window && self.text.is_char_boundary(self.pos))
                .then(|| rules.start(&self.text[..window], self.pos))
                .flatten();
            self.next_inner = Upcoming {
                language: index,
                region: region_index,
                limit,
                start: start.unwrap_or(NEVER),
            };
        }
        if self.next_inner.start != self.pos {
            return false;
        }
        let Some(found) = rules.find(&self.text[..window], self.pos) else {
            self.next_inner.start = NEVER;
            return false;
        };
        let rule = &language.definition().strings[definition].inner[found.which];
        self.emit(*from, self.pos, region.style);
        *from = self.pos;
        if self.style_groups(rule, &found).is_none() {
            let next = self.next_char(self.pos);
            let start = (next <= window)
                .then(|| rules.start(&self.text[..window], next))
                .flatten();
            self.next_inner.start = start.unwrap_or(NEVER);
            return false;
        }
        *from = self.pos;
        true
    }
}

fn heredoc_end(line: &str, close: &str) -> Option<usize> {
    let content = line.trim_start();
    let rest = content.strip_prefix(close)?;
    let ended = !rest.starts_with(|c: char| c.is_alphanumeric() || c == '_');
    (ended && !close.is_empty()).then(|| line.len() - rest.len())
}

fn escape_length(rest: &str, escape: usize) -> usize {
    let mut chars = rest[escape..].chars();
    let Some(escaped) = chars.next() else {
        return escape;
    };
    let digits = |limit: usize, valid: fn(&char) -> bool| {
        rest[escape + 1..]
            .chars()
            .take(limit)
            .take_while(valid)
            .count()
    };
    let hexadecimal: fn(&char) -> bool = char::is_ascii_hexdigit;
    let tail = match escaped {
        'x' => digits(2, hexadecimal),
        'u' if chars.as_str().starts_with('{') => {
            rest[escape + 1..].find('}').map_or(0, |at| at + 1)
        }
        'u' => digits(4, hexadecimal),
        'U' => digits(8, hexadecimal),
        '0'..='7' => digits(2, |c| ('0'..='7').contains(c)),
        _ => 0,
    };
    escape + escaped.len_utf8() + tail
}
