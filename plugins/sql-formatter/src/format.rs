use crate::{
    split::split,
    token::{Dialect, Kind, Token, WORD_BYTES, tokenize},
    words::{Set, word, words},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Case {
    #[default]
    Upper,
    Lower,
    Keep,
}

const MAX_FORMATTED: usize = 900_000;
const MAX_MINIFIED: usize = 1_400_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fault {
    Unfinished(usize),
    Large,
}

#[derive(Clone, Debug)]
pub struct Style {
    pub case: Case,
    pub unit: String,
    pub newline: String,
    pub dialect: Dialect,
}

const BEFORE_PAREN: Set = words!(
    "all",
    "and",
    "any",
    "as",
    "between",
    "by",
    "check",
    "conflict",
    "distinct",
    "else",
    "except",
    "exists",
    "filter",
    "from",
    "group",
    "having",
    "in",
    "intersect",
    "into",
    "is",
    "join",
    "key",
    "lateral",
    "like",
    "not",
    "on",
    "or",
    "over",
    "select",
    "set",
    "then",
    "union",
    "using",
    "values",
    "when",
    "where",
    "with",
    "table"
);
const CLAUSES: Set = words!(
    "select",
    "from",
    "where",
    "having",
    "qualify",
    "group",
    "order",
    "limit",
    "offset",
    "fetch",
    "window",
    "union",
    "intersect",
    "minus",
    "except",
    "values",
    "set",
    "returning",
    "on",
    "using",
    "when",
    "join",
    "inner",
    "left",
    "right",
    "full",
    "outer",
    "cross",
    "natural",
    "semi",
    "anti",
    "asof",
    "global",
    "any",
    "all",
    "straight_join"
);
const JOINS: Set = words!(
    "inner",
    "left",
    "right",
    "full",
    "outer",
    "cross",
    "natural",
    "semi",
    "anti",
    "asof",
    "global",
    "any",
    "all",
    "straight_join"
);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Clause {
    None,
    With,
    Select,
    Set,
    Values,
    Limit,
    Condition,
    Duplicate,
    Other,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Shape {
    Query,
    List,
    Inline,
}

struct Scope {
    shape: Shape,
    level: usize,
    outer: usize,
    clause: Clause,
    between: bool,
    multi: bool,
    cases: Vec<Option<usize>>,
}

impl Scope {
    fn new(shape: Shape, level: usize, outer: usize) -> Self {
        Self {
            shape,
            level,
            outer,
            clause: Clause::None,
            between: false,
            multi: false,
            cases: Vec::new(),
        }
    }
}

struct Printer<'a> {
    style: &'a Style,
    tokens: Vec<&'a Token<'a>>,
    comments: Vec<(usize, &'a Token<'a>)>,
    next_comment: usize,
    start: usize,
    out: String,
    level: usize,
    scopes: Vec<Scope>,
    lists: Vec<bool>,
    long_cases: Vec<bool>,
    breaks: Vec<Option<usize>>,
    is_query: bool,
    makes_table: bool,
}

impl<'a> Printer<'a> {
    fn new(tokens: &'a [Token<'a>], style: &'a Style, out: String) -> Self {
        let mut kept = Vec::with_capacity(tokens.len());
        let mut comments = Vec::new();
        for token in tokens {
            if token.is_comment() {
                comments.push((kept.len(), token));
            } else {
                kept.push(token);
            }
        }
        Self {
            style,
            tokens: kept,
            comments,
            next_comment: 0,
            start: out.len(),
            out,
            level: 0,
            scopes: Vec::new(),
            lists: Vec::new(),
            long_cases: Vec::new(),
            breaks: Vec::new(),
            is_query: false,
            makes_table: false,
        }
    }

    fn held(&mut self, index: usize) -> &[(usize, &'a Token<'a>)] {
        let from = self.next_comment;
        while self
            .comments
            .get(self.next_comment)
            .is_some_and(|(place, _)| *place == index)
        {
            self.next_comment += 1;
        }
        &self.comments[from..self.next_comment]
    }

    fn has_text(&self) -> bool {
        self.out.len() > self.start
    }

    fn token(&self, index: usize) -> Option<&'a Token<'a>> {
        self.tokens.get(index).copied()
    }

    fn is(&self, index: usize, words: Set) -> bool {
        self.token(index).is_some_and(|token| token.is_any(words))
    }

    fn is_kind(&self, index: usize, kind: Kind) -> bool {
        self.token(index).is_some_and(|token| token.kind == kind)
    }

    fn after_dot(&self, index: usize) -> bool {
        index > 0 && self.tokens[index - 1].kind == Kind::Dot
    }

    fn is_unary(&self, index: usize) -> bool {
        if !matches!(self.tokens[index].text, "-" | "+" | "~" | "!") {
            return false;
        }
        let Some(before) = index.checked_sub(1).map(|i| self.tokens[i]) else {
            return true;
        };
        match before.kind {
            Kind::Open | Kind::Comma => true,
            Kind::Operator => !matches!(before.text, "]" | "?"),
            Kind::Word => {
                before.is_keyword()
                    && !before.is_any(words!("end", "null", "true", "false"))
                    && !self.after_dot(index - 1)
            }
            _ => false,
        }
    }

    fn spaced(&self, index: usize) -> bool {
        let Some(before) = index.checked_sub(1).map(|i| self.tokens[i]) else {
            return false;
        };
        let token = self.tokens[index];
        if matches!(token.kind, Kind::Comma | Kind::Semicolon | Kind::Close | Kind::Dot)
            || matches!(before.kind, Kind::Open | Kind::Dot)
        {
            return false;
        }
        let simple = |token: &Token| {
            matches!(token.kind, Kind::Word | Kind::Number) && WORD_BYTES[usize::from(token.text.as_bytes()[0])]
        };
        if token.spaced && simple(token) && (simple(before) || before.kind == Kind::Comma) {
            return true;
        }
        self.rarely_spaced(index, before, token)
    }

    #[inline(never)]
    fn rarely_spaced(&self, index: usize, before: &Token, token: &Token) -> bool {
        let is_operator = |token: &Token, text: &str| token.kind == Kind::Operator && token.text == text;
        let is_bracket = |token: &Token| is_operator(token, "[") || is_operator(token, "]");
        if is_operator(token, "]") || is_operator(before, "[") {
            return false;
        }
        let template = |t: &Token| t.kind == Kind::Quoted && (t.text.starts_with('{') || t.text.starts_with("${"));
        if template(before) || template(token) || is_operator(token, "@") || is_operator(before, "@") {
            return token.spaced;
        }
        let bracket = is_bracket(before) || is_bracket(token);
        if before.kind == Kind::Operator && token.kind == Kind::Operator && !bracket {
            return true;
        }
        if is_operator(token, "[") || is_operator(token, "::") {
            return false;
        }
        if is_operator(before, "::") {
            return token.text.starts_with(':');
        }
        if before.kind == Kind::Operator && self.is_unary(index - 1) {
            return token.text.starts_with(['@', ':', '#', '*']);
        }
        let named = matches!(before.kind, Kind::Word | Kind::Quoted | Kind::Text | Kind::Close);
        match token.kind {
            Kind::Open if before.kind == Kind::Quoted => token.spaced,
            Kind::Open if before.kind == Kind::Word => {
                token.spaced || before.is_any(BEFORE_PAREN) && !self.after_dot(index - 1)
            }
            Kind::Text if before.kind == Kind::Word => token.spaced || before.is_keyword(),
            Kind::Word if token.text.starts_with(['@', ':']) && named => token.spaced,
            Kind::Word if token.text.starts_with('@') && before.text.ends_with('<') => token.spaced,
            _ => true,
        }
    }

    fn write(&mut self, index: usize) {
        let token = self.tokens[index];
        let start = self.out.len();
        self.out.push_str(token.text);
        if token.word != 0 && self.style.case != Case::Keep {
            self.change_case(index, start);
        }
    }

    #[inline(never)]
    fn change_case(&mut self, index: usize, start: usize) {
        let token = self.tokens[index];
        let dotted = self.after_dot(index) || self.is_kind(index + 1, Kind::Dot);
        let before = words!("primary", "foreign", "unique", "duplicate");
        let key = token.is(word!("key")) && index > 0 && self.is(index - 1, before);
        if dotted || !key && !token.is_keyword() {
            return;
        }
        match self.style.case {
            Case::Upper => self.out[start..].make_ascii_uppercase(),
            _ => self.out[start..].make_ascii_lowercase(),
        }
    }

    fn line(&mut self, level: usize) {
        self.level = level;
        if self.has_text() {
            self.out.push_str(&self.style.newline);
            for _ in 0..level.min(100) {
                self.out.push_str(&self.style.unit);
            }
        }
    }

    fn opens_query(&self, mut index: usize) -> bool {
        while self.is_kind(index, Kind::Open) {
            index += 1;
        }
        self.is(index, words!("select", "with"))
    }

    fn joins_at(&self, index: usize) -> bool {
        let token = self.tokens[index];
        (token.is(word!("join")) || token.is_any(JOINS))
            && !(index > 0 && self.is(index - 1, JOINS))
            && self.joins(index)
    }

    fn joins(&self, index: usize) -> bool {
        let mut next = index;
        while next < index + 5 && self.is(next, JOINS) {
            next += 1;
        }
        self.is(next, words!("join"))
            || next > index && (self.is(next, words!("apply")) || self.is(index, words!("straight_join")))
    }

    fn clause(&self, index: usize, current: Clause) -> Option<Clause> {
        let token = self.tokens[index];
        if !token.is_any(CLAUSES) || self.after_dot(index) || self.is_kind(index + 1, Kind::Dot) {
            return None;
        }
        self.known_clause(index, current)
    }

    #[inline(never)]
    fn known_clause(&self, index: usize, current: Clause) -> Option<Clause> {
        let token = self.tokens[index];
        let before = |words: Set| index > 0 && self.is(index - 1, words);
        let next = |words: Set| self.is(index + 1, words);
        let merge = self.is(0, words!("merge"));
        let found = match token {
            t if t.is(word!("select")) => Clause::Select,
            t if t.is(word!("from")) && !before(words!("delete", "distinct")) => Clause::Other,
            t if t.is_any(words!("where", "having", "qualify")) => Clause::Condition,
            t if t.is_any(words!("group", "order")) && next(words!("by")) => Clause::Other,
            t if t.is(word!("limit")) => Clause::Limit,
            t if t.is(word!("offset")) && current != Clause::Limit => Clause::Limit,
            t if t.is(word!("fetch")) && next(words!("first", "next")) => Clause::Limit,
            t if t.is(word!("window")) && self.is(index + 2, words!("as")) => Clause::Other,
            t if t.is_any(words!("union", "intersect", "minus")) => Clause::Other,
            t if t.is(word!("except")) && (!self.is_kind(index + 1, Kind::Open) || self.opens_query(index + 1)) => {
                Clause::Other
            }
            t if t.is(word!("values")) && !merge && current != Clause::Duplicate => Clause::Values,
            t if t.is(word!("set")) && merge => return None,
            t if t.is(word!("set")) => Clause::Set,
            t if t.is(word!("returning")) => Clause::Other,
            t if t.is(word!("on")) && next(words!("conflict")) => Clause::Other,
            t if t.is(word!("on")) && next(words!("duplicate")) => Clause::Duplicate,
            t if t.is(word!("using")) && (merge || self.is(0, words!("delete")) && current != Clause::Condition) => {
                Clause::Other
            }
            t if t.is(word!("when")) && merge => Clause::Other,
            _ if self.joins_at(index) => Clause::Other,
            _ => return None,
        };
        Some(found)
    }

    fn first_item(&self, select: usize) -> usize {
        let mut index = select + 1;
        while self.is(index, words!("distinct", "all", "distinctrow", "top")) {
            let top = self.is(index, words!("top"));
            index += 1;
            if top || self.is(index, words!("on")) {
                index += usize::from(!top);
                if self.is_kind(index, Kind::Open) {
                    index = self.closing(index);
                }
                index += 1;
                index += usize::from(self.is(index, words!("percent")));
            }
        }
        index
    }

    fn closing(&self, open: usize) -> usize {
        let mut depth = 0;
        for (index, token) in self.tokens.iter().enumerate().skip(open) {
            match token.kind {
                Kind::Open => depth += 1,
                Kind::Close => depth -= 1,
                _ => {}
            }
            if depth == 0 {
                return index;
            }
        }
        self.tokens.len()
    }

    fn lists(&self) -> Vec<bool> {
        let mut multi = vec![false; self.tokens.len()];
        let mut owners: Vec<(Option<usize>, Clause)> = vec![(None, Clause::None)];
        for (index, token) in self.tokens.iter().enumerate() {
            if token.word != 0 {
                if let Some(top) = owners.last_mut()
                    && let Some(clause) = self.clause(index, top.1)
                {
                    let is_list = matches!(clause, Clause::Select | Clause::Set | Clause::Values);
                    *top = (is_list.then_some(index), clause);
                }
            } else if token.kind == Kind::Comma {
                if let Some((Some(owner), _)) = owners.last() {
                    multi[*owner] = true;
                }
            } else if token.kind == Kind::Open {
                owners.push((None, Clause::None));
            } else if token.kind == Kind::Close && owners.len() > 1 {
                owners.pop();
            }
        }
        multi
    }

    fn long_cases(&self) -> Vec<bool> {
        let mut long = vec![false; self.tokens.len()];
        let mut open: Vec<(usize, usize)> = Vec::new();
        for (index, token) in self.tokens.iter().enumerate() {
            if !token.is_any(words!("case", "when", "select", "end")) {
                continue;
            }
            if token.is(word!("case")) && !self.after_dot(index) {
                open.push((index, 0));
            } else if token.is_any(words!("when", "select")) {
                if let Some(top) = open.last_mut() {
                    top.1 += if token.is(word!("when")) { 1 } else { 2 };
                }
            } else if token.is(word!("end"))
                && let Some((start, count)) = open.pop()
            {
                let length = token.end() - self.tokens[start].at;
                long[start] = count > 1 || length > 80;
                if long[start]
                    && let Some(top) = open.last_mut()
                {
                    top.1 += 2;
                }
            }
        }
        long
    }

    fn print(&mut self) {
        self.lists = self.lists();
        self.long_cases = self.long_cases();
        self.breaks = vec![None; self.tokens.len() + 1];
        let queries = words!(
            "select", "with", "insert", "update", "delete", "merge", "replace", "values", "explain", "from"
        );
        self.is_query = self.is(0, queries) || self.is_kind(0, Kind::Open);
        let creates = self.is(0, words!("create"));
        self.makes_table = creates && self.tokens.iter().take(6).any(|token| token.is(word!("table")));
        let shape = if self.is_query { Shape::Query } else { Shape::Inline };
        self.scopes.push(Scope::new(shape, 0, 0));
        for index in 0..self.tokens.len() {
            let token = self.tokens[index];
            let mut wanted = self.breaks[index];
            let mut closing = None;
            if token.word != 0 {
                wanted = self.known_word(index).or(wanted);
            } else if token.kind == Kind::Close {
                (wanted, closing) = self.close(wanted);
            }
            if self
                .comments
                .get(self.next_comment)
                .is_some_and(|(place, _)| *place == index)
            {
                self.commented(index, wanted, closing);
            } else if let Some(level) = wanted {
                self.line(level);
            } else if self.spaced(index) {
                self.out.push(' ');
            }
            self.write(index);
            if token.kind == Kind::Comma || token.kind == Kind::Open || token.is(word!("case")) {
                self.after(index);
            }
        }
        self.put_comments(self.tokens.len(), self.level);
    }

    #[inline(never)]
    fn close(&mut self, wanted: Option<usize>) -> (Option<usize>, Option<usize>) {
        if self.scopes.len() > 1
            && let Some(scope) = self.scopes.pop()
            && scope.shape != Shape::Inline
        {
            return (Some(scope.outer), Some(scope.level));
        }
        (wanted, None)
    }

    #[inline(never)]
    fn known_word(&mut self, index: usize) -> Option<usize> {
        if self.after_dot(index) {
            return None;
        }
        let token = self.tokens[index];
        let selects = !self.is_query && self.scopes.len() == 1 && token.is(word!("select")) && index > 0;
        if selects && (self.is(index - 1, words!("as")) || self.is_kind(index - 1, Kind::Close)) {
            self.scopes[0].shape = Shape::Query;
        }
        let scope = self.scopes.last()?;
        let query = scope.shape == Shape::Query && scope.cases.is_empty();
        if query && let Some(clause) = self.clause(index, scope.clause) {
            return self.start_clause(index, clause);
        }
        let scope = self.scopes.last_mut()?;
        if !token.is_any(words!(
            "with", "on", "between", "and", "or", "case", "when", "else", "end"
        )) {
            return None;
        }
        if token.is_any(words!("and", "or")) {
            let joins_range = token.is(word!("and")) && std::mem::replace(&mut scope.between, false);
            let breaks = query && scope.clause == Clause::Condition && !joins_range;
            return breaks.then_some(scope.level + 1);
        }
        if token.is(word!("with")) && query && scope.clause == Clause::None {
            scope.clause = Clause::With;
        } else if token.is(word!("on")) && query {
            scope.clause = Clause::Condition;
        } else if token.is(word!("between")) {
            scope.between = true;
        } else if token.is(word!("case")) {
            scope.cases.push(None);
        } else if token.is_any(words!("when", "else")) {
            return scope.cases.last().copied().flatten().map(|level| level + 1);
        } else if token.is(word!("end")) {
            return scope.cases.pop().flatten();
        }
        None
    }

    fn start_clause(&mut self, index: usize, clause: Clause) -> Option<usize> {
        let multi = self.lists[index];
        let first = if clause == Clause::Select {
            self.first_item(index)
        } else {
            index + 1
        };
        let scope = self.scopes.last_mut()?;
        scope.clause = clause;
        scope.multi = multi;
        let level = scope.level;
        if multi && let Some(place) = self.breaks.get_mut(first) {
            *place = Some(level + 1);
        }
        (index > 0 && self.tokens[index - 1].kind != Kind::Open).then_some(level)
    }

    #[inline(never)]
    fn after(&mut self, index: usize) {
        let token = self.tokens[index];
        let level = self.level;
        let base = self.scopes.len() == 1;
        let queries = token.kind == Kind::Open && self.opens_query(index + 1);
        let Some(scope) = self.scopes.last_mut() else { return };
        if token.kind == Kind::Comma {
            if !scope.cases.is_empty() {
                return;
            }
            self.breaks[index + 1] = match (scope.shape, scope.clause) {
                (Shape::Query, Clause::With) | (Shape::List, _) => Some(scope.level),
                (Shape::Query, Clause::Select | Clause::Set | Clause::Values) if scope.multi => Some(scope.level + 1),
                _ => None,
            };
        } else if token.kind == Kind::Open {
            let shape = if queries {
                Shape::Query
            } else if base && std::mem::replace(&mut self.makes_table, false) {
                Shape::List
            } else {
                Shape::Inline
            };
            if shape != Shape::Inline {
                self.breaks[index + 1] = Some(level + 1);
            }
            self.scopes.push(Scope::new(shape, level + 1, level));
        } else if self.long_cases[index]
            && let Some(place) = scope.cases.last_mut()
        {
            *place = Some(level);
        }
    }

    #[inline(never)]
    fn commented(&mut self, index: usize, wanted: Option<usize>, closing: Option<usize>) {
        let ends_line = self.put_comments(index, closing.or(wanted).unwrap_or(self.level));
        match wanted {
            Some(level) => self.line(level),
            None if ends_line => self.line(self.level),
            None => self.out.push(' '),
        }
    }

    #[inline(never)]
    fn put_comments(&mut self, index: usize, level: usize) -> bool {
        let mut line_open = false;
        for (_, comment) in self.held(index).to_vec() {
            if comment.breaks > 0 || line_open {
                self.line(level);
            } else if self.has_text() {
                self.out.push(' ');
            }
            self.out.push_str(comment.text.trim_end());
            line_open = comment.kind == Kind::LineComment;
        }
        line_open
            || index > 0
                && self.comments[..self.next_comment]
                    .last()
                    .is_some_and(|(_, c)| c.breaks > 0)
    }

    fn print_line(&mut self) {
        for index in 0..=self.tokens.len() {
            let held = self.held(index).to_vec();
            for (_, comment) in &held {
                if self.has_text() {
                    self.out.push(' ');
                }
                if comment.kind == Kind::LineComment {
                    let body = comment.text.trim_start_matches(['-', '#']).trim().replace("*/", "* /");
                    self.out.push_str(&format!("/* {} */", body.replace("/*", "/ *")));
                } else {
                    self.out.push_str(comment.text);
                }
            }
            if index < self.tokens.len() {
                if !held.is_empty() || self.spaced(index) {
                    self.out.push(' ');
                }
                self.write(index);
            }
        }
    }
}

#[cfg(test)]
fn same(before: &[Token], after: &str, dialect: Dialect) -> bool {
    let Ok(after) = tokenize(after, dialect) else {
        return false;
    };
    let pairs = before.iter().zip(&after);
    before.len() == after.len()
        && pairs
            .into_iter()
            .all(|(a, b)| a.kind == b.kind && a.text.trim_end().eq_ignore_ascii_case(b.text.trim_end()))
}

fn source<'a>(text: &'a str, tokens: &[Token]) -> &'a str {
    match (tokens.first(), tokens.last()) {
        (Some(first), Some(last)) => &text[first.at..last.end()],
        _ => "",
    }
}

pub fn format(text: &str, style: &Style) -> Result<String, Fault> {
    let tokens = tokenize(text, style.dialect).map_err(Fault::Unfinished)?;
    if tokens.len() > MAX_FORMATTED {
        return Err(Fault::Large);
    }
    let mut out = String::with_capacity(text.len() * 3 / 2);
    let mut was_short = false;
    let mut was_raw = false;
    for statement in split(&tokens) {
        let part = &tokens[statement.range];
        let start = out.len();
        if statement.raw {
            out.push_str(source(text, part));
        } else {
            let mut printer = Printer::new(part, style, out);
            printer.print();
            out = printer.out;
        }
        let short = !out.as_bytes()[start..].iter().any(|b| matches!(b, b'\n' | b'\r'));
        if start > 0 {
            let near = part[0].breaks == 1 && (was_short && short || was_raw || statement.raw && short);
            let gap = style.newline.repeat(if near { 1 } else { 2 });
            out.insert_str(start, &gap);
        }
        was_short = short;
        was_raw = statement.raw && short;
    }
    Ok(out)
}

pub fn minify(text: &str, style: &Style) -> Result<String, Fault> {
    let tokens = tokenize(text, style.dialect).map_err(Fault::Unfinished)?;
    if tokens.len() > MAX_MINIFIED {
        return Err(Fault::Large);
    }
    let keep = Style {
        case: Case::Keep,
        ..style.clone()
    };
    let mut out = String::with_capacity(text.len());
    let mut was_raw = false;
    for statement in split(&tokens) {
        let part = &tokens[statement.range];
        if !out.is_empty() {
            out.push_str(if statement.raw || was_raw { &style.newline } else { " " });
        }
        was_raw = statement.raw;
        if statement.raw {
            out.push_str(source(text, part));
            continue;
        }
        let mut printer = Printer::new(part, &keep, out);
        printer.print_line();
        out = printer.out;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn style(case: Case) -> Style {
        Style {
            case,
            unit: "  ".into(),
            newline: "\n".into(),
            dialect: Dialect::default(),
        }
    }

    fn pretty(text: &str) -> String {
        let style = style(Case::Upper);
        let out = format(text, &style).unwrap();
        let before = tokenize(text, style.dialect).unwrap();
        assert!(same(&before, &out, style.dialect), "{out}");
        assert_eq!(format(&out, &style).unwrap(), out, "stable");
        out
    }

    #[test]
    fn breaks_clauses_joins_and_conditions() {
        let text = "select distinct a.id,count(*) as n, -x from t a left outer join u on u.id=a.id and u.k in (1,2) \
                    where a.d between 1 and 2 and (b or c) group by a.id, 2 having count(*)>1 order by n desc limit 5 offset 2;";
        let expected = "SELECT DISTINCT\n  a.id,\n  count(*) AS n,\n  -x\nFROM t a\n\
                        LEFT OUTER JOIN u ON u.id = a.id\n  AND u.k IN (1, 2)\n\
                        WHERE a.d BETWEEN 1 AND 2\n  AND (b OR c)\nGROUP BY a.id, 2\nHAVING count(*) > 1\n\
                        ORDER BY n DESC\nLIMIT 5 OFFSET 2;";
        assert_eq!(pretty(text), expected);
    }

    #[test]
    fn nests_queries_and_cases() {
        let text = "with x as (select 1), y as (select a, b from x where exists (select 1 from z)) \
                    select case when a=1 then 'one' when a=2 then 'two' else 'many' end as w, case when a then b end from y \
                    union all select extract(year from d), sum(q) over (partition by a order by b) from z";
        let expected = "WITH x AS (\n  SELECT 1\n),\ny AS (\n  SELECT\n    a,\n    b\n  FROM x\n  WHERE EXISTS (\n    \
                        SELECT 1\n    FROM z\n  )\n)\nSELECT\n  CASE\n    WHEN a = 1 THEN 'one'\n    WHEN a = 2 THEN 'two'\n    \
                        ELSE 'many'\n  END AS w,\n  CASE WHEN a THEN b END\nFROM y\nUNION ALL\nSELECT\n  \
                        extract(year FROM d),\n  sum(q) OVER (PARTITION BY a ORDER BY b)\nFROM z";
        assert_eq!(pretty(text), expected);
    }

    #[test]
    fn writes_changes() {
        assert_eq!(
            pretty("insert into t(a,b) values (1,'x'),(2,'y') on conflict (a) do update set b=excluded.b;"),
            "INSERT INTO t(a, b)\nVALUES\n  (1, 'x'),\n  (2, 'y')\nON CONFLICT (a) DO UPDATE\nSET b = excluded.b;"
        );
        assert_eq!(
            pretty("update t set a=1,b=b+1 where id=3; delete from t where a is distinct from b"),
            "UPDATE t\nSET\n  a = 1,\n  b = b + 1\nWHERE id = 3;\n\nDELETE FROM t\nWHERE a IS DISTINCT FROM b"
        );
        assert_eq!(
            pretty("create table t (id int primary key, n decimal(10,2) default 0);"),
            "CREATE TABLE t (\n  id INT PRIMARY KEY,\n  n DECIMAL(10, 2) DEFAULT 0\n);"
        );
        assert_eq!(pretty("grant select on t to u;"), "GRANT SELECT ON t TO u;");
        assert_eq!(pretty("create view v as select 1"), "CREATE VIEW v AS\nSELECT 1");
        assert_eq!(
            pretty(
                "merge into t using s on t.a=s.a when matched then update set b=1, c=2 when not matched then insert (a) values (1);"
            ),
            "MERGE INTO t\nUSING s ON t.a = s.a\nWHEN MATCHED THEN UPDATE SET b = 1, c = 2\n\
             WHEN NOT MATCHED THEN INSERT (a) VALUES (1);"
        );
    }

    #[test]
    fn keeps_comments() {
        let text = "-- top\nselect a, -- first\n  /* own */\n b --last\nfrom t /* in */ where x -- end\n;\n-- tail";
        let expected =
            "-- top\nSELECT\n  a, -- first\n  /* own */\n  b --last\nFROM t /* in */\nWHERE x -- end\n;\n\n-- tail";
        assert_eq!(pretty(text), expected);
    }

    #[test]
    fn respects_the_case_option_and_names() {
        let text = "Select t.Select, \"From\", N'x' From T";
        assert_eq!(
            format(text, &style(Case::Keep)).unwrap(),
            "Select\n  t.Select,\n  \"From\",\n  N'x'\nFrom T"
        );
        assert_eq!(
            format(text, &style(Case::Lower)).unwrap(),
            "select\n  t.Select,\n  \"From\",\n  N'x'\nfrom T"
        );
    }

    #[test]
    fn keeps_adjacent_simple_statements_together() {
        assert_eq!(
            pretty("set a = 1;\nset b = 2;\n\n\nselect 1"),
            "SET a = 1;\nSET b = 2;\n\nSELECT 1"
        );
        assert_eq!(
            pretty("select 1\nGO\nselect a,b\nGO"),
            "SELECT 1\nGO\nSELECT\n  a,\n  b\nGO"
        );
    }

    #[test]
    fn minifies() {
        let text = "SELECT a , -- first */ one\n  b::int\nFROM   t\nWHERE a - -1 > 2;\n\nselect 'a  b'";
        let expected = "SELECT a, /* first * / one */ b::int FROM t WHERE a - -1 > 2; select 'a  b'";
        assert_eq!(minify(text, &style(Case::Upper)).unwrap(), expected);
    }

    #[test]
    fn survives_anything() {
        let parts = [
            "select",
            "(",
            ")",
            ",",
            "case",
            "when",
            "end",
            "a",
            "-",
            "'x'",
            ";",
            "from",
            "/* c */",
            "-- d\n",
            ".",
            "è",
            "[",
            "]",
            "{{x}}",
            "::",
            "between",
            "and",
            "with",
            "as",
            "join",
            "left",
            "begin",
            "go",
            "\n",
            "create",
            "table",
            "*",
            "@",
            "<",
            "@v",
            ":p",
            "values",
            "set",
            "on",
            "$1",
            "else",
            "function",
            "delimiter",
            "/",
        ];
        let mut seed = 7u32;
        for _ in 0..3000 {
            let mut text = String::new();
            for _ in 0..14 {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
                text.push_str(parts[(seed >> 16) as usize % parts.len()]);
                if seed & 0x4000 == 0 {
                    text.push(' ');
                }
            }
            let style = style(Case::Lower);
            if let Ok(out) = format(&text, &style) {
                let before = tokenize(&text, style.dialect).unwrap();
                assert!(same(&before, &out, style.dialect), "{text:?}\n{out:?}");
                minify(&text, &style).unwrap();
            }
        }
    }
}
