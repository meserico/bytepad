use std::collections::{BTreeSet, HashMap};
use std::sync::OnceLock;

use crate::definition::{BlockComment, CommentPosition, LanguageDef, StringDef};
use crate::pattern::PatternSet;
use crate::{Style, Symbol, SyntaxError, symbols};

pub(crate) const WORD: u8 = 1;
pub(crate) const WORD_START: u8 = 2;
pub(crate) const NUMBER_PREFIX: u8 = 4;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Fold {
    Open,
    Middle,
    Close,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Word {
    pub style: Option<Style>,
    pub next: Option<Style>,
    pub fold: Option<Fold>,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) enum TokenKind {
    LineComment,
    DocComment,
    Region(u16),
    Operator,
    Plain,
}

pub(crate) struct Token {
    pub text: Box<str>,
    pub kind: TokenKind,
    pub fold: Option<Fold>,
}

#[derive(Default)]
pub(crate) struct ByteSet([u64; 4]);

impl ByteSet {
    pub fn insert(&mut self, byte: u8) {
        self.0[usize::from(byte >> 6)] |= 1 << (byte & 63);
    }

    pub fn contains(&self, byte: u8) -> bool {
        self.0[usize::from(byte >> 6)] & (1 << (byte & 63)) != 0
    }
}

pub(crate) struct Region {
    pub open: Box<str>,
    pub close: Box<str>,
    pub style: Style,
    pub escape: Box<str>,
    pub doubled: bool,
    pub multiline: bool,
    pub nested: bool,
    pub heredoc: bool,
    pub line_start: bool,
    pub fold: bool,
    pub dynamic: bool,
    pub interpolation: Box<[(Box<str>, Box<str>)]>,
    pub inner: Option<PatternSet>,
    pub definition: Option<usize>,
    pub stops: ByteSet,
}

impl Region {
    fn from_comment(comment: &BlockComment, fold: bool) -> Self {
        Self {
            open: comment.open.as_str().into(),
            close: comment.close.as_str().into(),
            style: comment.style,
            escape: "".into(),
            doubled: false,
            multiline: true,
            nested: comment.nested,
            heredoc: false,
            line_start: comment.line_start,
            fold,
            dynamic: comment.pattern && comment.close.contains('$'),
            interpolation: Box::default(),
            inner: None,
            definition: None,
            stops: ByteSet::default(),
        }
        .with_stops()
    }

    fn from_string(
        string: &StringDef,
        index: usize,
        case_sensitive: bool,
    ) -> Result<Self, SyntaxError> {
        let region = Self {
            open: string.open.as_str().into(),
            close: string.close.as_str().into(),
            style: string.style,
            escape: string.escape.as_str().into(),
            doubled: string.doubled,
            multiline: string.multiline || string.heredoc,
            nested: string.nested,
            heredoc: string.heredoc,
            line_start: false,
            fold: false,
            dynamic: string.pattern && string.close.contains('$'),
            interpolation: string
                .interpolation
                .iter()
                .filter(|item| !item.open.is_empty() && !item.close.is_empty())
                .map(|item| (item.open.as_str().into(), item.close.as_str().into()))
                .collect(),
            inner: PatternSet::new(
                string.inner.iter().map(|rule| rule.pattern.as_str()),
                case_sensitive,
            )?,
            definition: Some(index),
            stops: ByteSet::default(),
        };
        Ok(region.with_stops())
    }

    fn with_stops(mut self) -> Self {
        let interpolation = self.interpolation.iter().map(|(open, _)| open);
        let first_bytes = [&self.close, &self.escape]
            .into_iter()
            .chain(self.nested.then_some(&self.open))
            .chain(interpolation)
            .filter_map(|text| text.bytes().next());
        for byte in first_bytes {
            self.stops.insert(byte);
        }
        self
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Action {
    Region(u16),
    Rule(u16),
    Embed(u16),
}

pub struct Language {
    definition: LanguageDef,
    words: HashMap<Box<str>, Word>,
    prefixes: Vec<(Box<str>, Style)>,
    longest_word: usize,
    completion: Box<[Box<str>]>,
    tokens: Box<[Token]>,
    token_ranges: Box<[(u16, u16); 256]>,
    classes: Box<[u8; 256]>,
    pub(crate) regions: Box<[Region]>,
    pub(crate) actions: Box<[Action]>,
    pub(crate) rules: Option<PatternSet>,
    pub(crate) templates: Option<PatternSet>,
    pub(crate) template_indices: Box<[u16]>,
    pub(crate) sections: Option<PatternSet>,
    pub(crate) line_open: Option<PatternSet>,
    pub(crate) line_close: Option<PatternSet>,
    symbols: OnceLock<Option<PatternSet>>,
    pub(crate) numbers: bool,
    pub(crate) plain: bool,
    pub(crate) digit_words: bool,
}

impl Language {
    pub(crate) fn plain() -> Self {
        let mut definition = LanguageDef::default();
        definition.numbers.enabled = false;
        let mut language = Self::compile(definition).unwrap_or_else(|_| unreachable!());
        language.plain = true;
        language
    }

    pub(crate) fn compile(definition: LanguageDef) -> Result<Self, SyntaxError> {
        let sensitive = definition.case_sensitive;
        let classes = classify(&definition);
        let regions = compile_regions(&definition)?;
        let (rules, actions) = compile_rules(&definition)?;
        let template_indices: Box<[u16]> = indices(&definition, true).collect();
        let templates = PatternSet::new(
            template_indices
                .iter()
                .map(|index| definition.embedded[usize::from(*index)].open.as_str()),
            sensitive,
        )?;
        let set =
            |patterns: &[String]| PatternSet::new(patterns.iter().map(String::as_str), sensitive);
        let sections = PatternSet::new(
            definition
                .fold
                .sections
                .iter()
                .map(|section| section.pattern.as_str()),
            sensitive,
        )?;
        let line_open = set(&definition.fold.line_open)?;
        let line_close = set(&definition.fold.line_close)?;
        PatternSet::new(
            definition
                .symbols
                .iter()
                .map(|symbol| symbol.pattern.as_str()),
            sensitive,
        )?;
        let is_word = |text: &str| {
            text.bytes()
                .all(|byte| byte >= 128 || classes[usize::from(byte)] & (WORD | WORD_START) != 0)
        };
        let words = compile_words(&definition, is_word);
        let prefixes = definition
            .keywords
            .iter()
            .filter(|group| group.prefix)
            .flat_map(|group| {
                let normalize = |word: &String| (normalized(word, sensitive), group.style);
                group.words.iter().map(normalize).collect::<Vec<_>>()
            })
            .collect();
        let (tokens, token_ranges) = compile_tokens(&definition, &regions, is_word);
        Ok(Self {
            longest_word: words.keys().map(|word| word.len()).max().unwrap_or(0),
            completion: completion_words(&definition),
            numbers: definition.numbers.enabled,
            prefixes,
            tokens,
            token_ranges,
            classes,
            regions,
            actions,
            rules,
            templates,
            template_indices,
            sections,
            line_open,
            line_close,
            symbols: OnceLock::new(),
            plain: false,
            digit_words: words.keys().any(|word| {
                word.trim_start_matches('.')
                    .starts_with(|c: char| c.is_ascii_digit())
            }),
            words,
            definition,
        })
    }

    pub fn definition(&self) -> &LanguageDef {
        &self.definition
    }

    pub fn id(&self) -> &str {
        &self.definition.id
    }

    pub fn name(&self) -> &str {
        &self.definition.name
    }

    pub fn completion_words(&self) -> &[Box<str>] {
        &self.completion
    }

    pub fn signatures(&self, function: &str) -> &[String] {
        let signatures = &self.definition.signatures;
        if let Some(found) = signatures.get(function) {
            return found;
        }
        if self.definition.case_sensitive {
            return &[];
        }
        signatures
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(function))
            .map_or(&[], |(_, found)| found)
    }

    pub fn symbols(&self, lines: &mut dyn Iterator<Item = &str>) -> Vec<Symbol> {
        symbols::collect(self, lines)
    }

    pub fn folds_by_indentation(&self) -> bool {
        self.definition.fold.indentation
    }

    pub(crate) fn symbol_patterns(&self) -> Option<&PatternSet> {
        self.symbols
            .get_or_init(|| {
                let patterns = self
                    .definition
                    .symbols
                    .iter()
                    .map(|symbol| symbol.pattern.as_str());
                PatternSet::new(patterns, self.definition.case_sensitive).unwrap_or(None)
            })
            .as_ref()
    }

    pub(crate) fn is_keyword(&self, text: &str) -> bool {
        self.word(text)
            .is_some_and(|word| matches!(word.style, Some(Style::Keyword | Style::Keyword2)))
    }

    pub(crate) fn class(&self, byte: u8) -> u8 {
        self.classes[usize::from(byte)]
    }

    pub(crate) fn word(&self, text: &str) -> Option<Word> {
        let exact = |text: &str| {
            let found = (text.len() <= self.longest_word)
                .then(|| self.words.get(text).copied())
                .flatten();
            let prefix = || {
                self.prefixes
                    .iter()
                    .find(|(prefix, _)| text.starts_with(&**prefix))
                    .map(|(_, style)| Word {
                        style: Some(*style),
                        ..Word::default()
                    })
            };
            found.or_else(prefix)
        };
        if self.definition.case_sensitive || !text.bytes().any(|byte| byte.is_ascii_uppercase()) {
            exact(text)
        } else if text.len() <= self.longest_word || !self.prefixes.is_empty() {
            exact(&text.to_ascii_lowercase())
        } else {
            None
        }
    }

    pub(crate) fn tokens_at(&self, first: u8) -> &[Token] {
        let (start, end) = self.token_ranges[usize::from(first)];
        &self.tokens[usize::from(start)..usize::from(end)]
    }

    pub(crate) fn token_matches(&self, token: &str, text: &str) -> bool {
        if self.definition.case_sensitive {
            return text.starts_with(token);
        }
        text.as_bytes()
            .get(..token.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(token.as_bytes()))
    }
}

fn normalized(word: &str, case_sensitive: bool) -> Box<str> {
    if case_sensitive {
        word.into()
    } else {
        word.to_ascii_lowercase().into()
    }
}

fn classify(definition: &LanguageDef) -> Box<[u8; 256]> {
    let mut classes = Box::new([0u8; 256]);
    for byte in 0..=127u8 {
        let index = usize::from(byte);
        if byte.is_ascii_alphabetic() || byte == b'_' {
            classes[index] = WORD | WORD_START;
        } else if byte.is_ascii_digit() {
            classes[index] = WORD;
        }
    }
    for byte in definition.word_chars.bytes().filter(u8::is_ascii) {
        classes[usize::from(byte)] |= WORD;
    }
    for byte in definition.word_starts.bytes().filter(u8::is_ascii) {
        classes[usize::from(byte)] |= WORD_START;
    }
    for prefix in &definition.numbers.prefixes {
        if let Some(byte) = prefix.bytes().next().filter(|byte| !byte.is_ascii_digit()) {
            classes[usize::from(byte.to_ascii_lowercase())] |= NUMBER_PREFIX;
            classes[usize::from(byte.to_ascii_uppercase())] |= NUMBER_PREFIX;
        }
    }
    classes
}

fn compile_regions(definition: &LanguageDef) -> Result<Box<[Region]>, SyntaxError> {
    let comments = definition
        .block_comments
        .iter()
        .map(|comment| Ok(Region::from_comment(comment, definition.fold.comments)));
    let strings = definition
        .strings
        .iter()
        .enumerate()
        .map(|(index, string)| Region::from_string(string, index, definition.case_sensitive));
    comments.chain(strings).collect()
}

fn indices(definition: &LanguageDef, anywhere: bool) -> impl Iterator<Item = u16> {
    definition
        .embedded
        .iter()
        .enumerate()
        .filter(move |(_, embed)| {
            !embed.open.is_empty() && embed.tag.is_empty() && embed.anywhere == anywhere
        })
        .map(|(index, _)| index as u16)
}

fn compile_rules(
    definition: &LanguageDef,
) -> Result<(Option<PatternSet>, Box<[Action]>), SyntaxError> {
    let mut patterns = Vec::new();
    let mut actions = Vec::new();
    for index in indices(definition, false) {
        patterns.push(definition.embedded[usize::from(index)].open.as_str());
        actions.push(Action::Embed(index));
    }
    let comments = definition
        .block_comments
        .iter()
        .map(|comment| (&comment.open, comment.pattern));
    let strings = definition
        .strings
        .iter()
        .map(|string| (&string.open, string.pattern));
    for (index, (open, pattern)) in comments.chain(strings).enumerate() {
        if pattern && !open.is_empty() {
            patterns.push(open);
            actions.push(Action::Region(index as u16));
        }
    }
    for (index, rule) in definition.rules.iter().enumerate() {
        if !rule.pattern.is_empty() {
            patterns.push(&rule.pattern);
            actions.push(Action::Rule(index as u16));
        }
    }
    let set = PatternSet::new(patterns, definition.case_sensitive)?;
    Ok((set, actions.into()))
}

fn fold_tokens(definition: &LanguageDef) -> impl Iterator<Item = (&String, Fold)> {
    definition.fold.pairs.iter().flat_map(|pair| {
        let open = pair.open.iter().map(|word| (word, Fold::Open));
        let middle = pair.middle.iter().map(|word| (word, Fold::Middle));
        let close = pair.close.iter().map(|word| (word, Fold::Close));
        open.chain(middle).chain(close)
    })
}

fn compile_words(
    definition: &LanguageDef,
    is_word: impl Fn(&str) -> bool,
) -> HashMap<Box<str>, Word> {
    let sensitive = definition.case_sensitive;
    let mut words: HashMap<Box<str>, Word> = HashMap::new();
    for group in definition.keywords.iter().filter(|group| !group.prefix) {
        for word in &group.words {
            words.entry(normalized(word, sensitive)).or_insert(Word {
                style: Some(group.style),
                next: group.next,
                fold: None,
            });
        }
    }
    for (word, fold) in fold_tokens(definition).filter(|(word, _)| is_word(word)) {
        words.entry(normalized(word, sensitive)).or_default().fold = Some(fold);
    }
    words.shrink_to_fit();
    words
}

type TokenTable = (Box<[Token]>, Box<[(u16, u16); 256]>);

fn compile_tokens(
    definition: &LanguageDef,
    regions: &[Region],
    is_word: impl Fn(&str) -> bool,
) -> TokenTable {
    let mut tokens: Vec<Token> = Vec::new();
    let mut add = |text: &str, kind| {
        if !text.is_empty() {
            tokens.push(Token {
                text: normalized(text, definition.case_sensitive),
                kind,
                fold: None,
            });
        }
    };
    for open in &definition.line_comments {
        add(open, TokenKind::LineComment);
    }
    for open in &definition.doc_comments {
        add(open, TokenKind::DocComment);
    }
    let is_pattern = |index: usize| match index.checked_sub(definition.block_comments.len()) {
        None => definition.block_comments[index].pattern,
        Some(index) => definition.strings[index].pattern,
    };
    for (index, region) in regions
        .iter()
        .enumerate()
        .filter(|(index, _)| !is_pattern(*index))
    {
        add(&region.open, TokenKind::Region(index as u16));
    }
    for operator in &definition.operators {
        add(operator, TokenKind::Operator);
    }
    for (text, fold) in fold_tokens(definition) {
        if text.is_empty() || is_word(text) {
            continue;
        }
        let text = normalized(text, definition.case_sensitive);
        match tokens.iter_mut().find(|token| token.text == text) {
            Some(token) => token.fold = Some(fold),
            None => tokens.push(Token {
                text,
                kind: TokenKind::Plain,
                fold: Some(fold),
            }),
        }
    }
    let order = |token: &Token| {
        (
            token.text.as_bytes()[0],
            usize::MAX - token.text.len(),
            token.kind,
        )
    };
    tokens.sort_by_key(order);
    tokens.truncate(usize::from(u16::MAX));
    let mut ranges = Box::new([(0u16, 0u16); 256]);
    for (index, token) in tokens.iter().enumerate() {
        let first = token.text.as_bytes()[0];
        for byte in [first, first.to_ascii_uppercase()] {
            if byte != first && definition.case_sensitive {
                continue;
            }
            let range = &mut ranges[usize::from(byte)];
            if range.1 == 0 {
                range.0 = index as u16;
            }
            range.1 = index as u16 + 1;
        }
    }
    (tokens.into(), ranges)
}

fn completion_words(definition: &LanguageDef) -> Box<[Box<str>]> {
    let keywords = definition.keywords.iter().filter(|group| !group.prefix);
    let words: BTreeSet<&str> = keywords
        .flat_map(|group| &group.words)
        .chain(definition.signatures.keys())
        .map(String::as_str)
        .filter(|word| word.len() > 1)
        .collect();
    words.into_iter().map(Box::from).collect()
}

pub(crate) fn comment_position_allows(position: CommentPosition, text: &str, at: usize) -> bool {
    match position {
        CommentPosition::Anywhere => true,
        CommentPosition::AfterSpace => {
            at == 0 || matches!(text.as_bytes()[at - 1], b' ' | b'\t' | b';' | b'(' | b')')
        }
        CommentPosition::LineStart => is_line_start(text, at),
    }
}

pub(crate) fn is_line_start(text: &str, at: usize) -> bool {
    text.as_bytes()[..at]
        .iter()
        .all(|b| matches!(b, b' ' | b'\t'))
}
