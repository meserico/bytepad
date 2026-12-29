use crate::lorem;

const MAX_ELEMENTS: usize = 5000;
const MAX_BYTES: usize = 2 << 20;
const MAX_DEPTH: usize = 100;
const VOID: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track", "wbr",
];
const INLINE: &[&str] = &[
    "a", "abbr", "b", "bdi", "bdo", "br", "button", "cite", "code", "data", "del", "dfn", "em", "i", "img", "input",
    "ins", "kbd", "label", "mark", "output", "q", "s", "samp", "small", "span", "strong", "sub", "sup", "time", "u",
    "var", "wbr",
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dialect {
    Html,
    Xml,
    Jsx,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Failure {
    Invalid,
    TooLarge,
}

pub struct Layout<'a> {
    pub dialect: Dialect,
    pub indent: &'a str,
    pub unit: &'a str,
}

#[derive(Debug, PartialEq)]
pub struct Output {
    pub text: String,
    pub caret: Option<usize>,
}

#[derive(Clone, Copy, PartialEq)]
enum Repeat {
    Once,
    Times(usize),
    PerLine,
}

type Attributes = Vec<(String, Option<String>)>;

struct Node {
    name: String,
    attributes: Attributes,
    text: Option<String>,
    repeat: Repeat,
    group: bool,
    children: Vec<usize>,
}

struct Parser<'a> {
    source: &'a str,
    at: usize,
    nodes: Vec<Node>,
}

impl Parser<'_> {
    fn peek(&self) -> Option<char> {
        self.source[self.at..].chars().next()
    }

    fn eat(&mut self, wanted: char) -> bool {
        let found = self.peek() == Some(wanted);
        if found {
            self.at += wanted.len_utf8();
        }
        found
    }

    fn word(&mut self) -> &str {
        let start = self.at;
        let mut previous = ' ';
        while let Some(c) = self.peek()
            && (c.is_alphanumeric() || "-_:$".contains(c) || (c == '@' && previous == '$'))
        {
            previous = c;
            self.at += c.len_utf8();
        }
        &self.source[start..self.at]
    }

    fn push(&mut self, node: Node, parent: usize) -> usize {
        self.nodes.push(node);
        let id = self.nodes.len() - 1;
        self.nodes[parent].children.push(id);
        id
    }

    fn level(&mut self, root: usize, depth: usize) -> Result<(), Failure> {
        if depth > MAX_DEPTH {
            return Err(Failure::TooLarge);
        }
        let mut parents = vec![root];
        loop {
            let parent = *parents.last().unwrap_or(&root);
            let mut last = if self.eat('(') {
                let id = self.push(Node::new(true), parent);
                self.level(id, depth + 1)?;
                if !self.eat(')') || self.nodes[id].children.is_empty() {
                    return Err(Failure::Invalid);
                }
                self.nodes[id].repeat = self.repeat()?;
                id
            } else {
                let node = self.element()?;
                self.push(node, parent)
            };
            match self.peek() {
                Some('+') => self.at += 1,
                Some('>') => {
                    self.at += 1;
                    while self.nodes[last].group
                        && let Some(child) = self.nodes[last].children.last()
                    {
                        last = *child;
                    }
                    parents.push(last);
                    if parents.len() > MAX_DEPTH {
                        return Err(Failure::TooLarge);
                    }
                }
                Some('^') => {
                    while self.eat('^') {
                        if parents.len() > 1 {
                            parents.pop();
                        }
                    }
                }
                Some(')') if depth > 0 => return Ok(()),
                None => return Ok(()),
                _ => return Err(Failure::Invalid),
            }
        }
    }

    fn element(&mut self) -> Result<Node, Failure> {
        let start = self.at;
        let mut node = Node::new(false);
        node.name = self.word().to_owned();
        loop {
            match self.peek() {
                Some('.') => {
                    self.at += 1;
                    let class = self.word().to_owned();
                    match node.attributes.iter_mut().find(|(name, _)| name == "class") {
                        Some((_, Some(value))) => {
                            value.push(' ');
                            value.push_str(&class);
                        }
                        _ => node.attributes.push(("class".into(), Some(class))),
                    }
                }
                Some('#') => {
                    self.at += 1;
                    let id = self.word().to_owned();
                    node.attributes.push(("id".into(), Some(id)));
                }
                Some('[') => {
                    self.at += 1;
                    self.attributes(&mut node.attributes)?;
                }
                Some('{') => {
                    self.at += 1;
                    let text = self.text()?;
                    node.text.get_or_insert_default().push_str(&text);
                }
                Some('*') => node.repeat = self.repeat()?,
                _ => break,
            }
        }
        if self.at == start {
            Err(Failure::Invalid)
        } else {
            Ok(node)
        }
    }

    fn repeat(&mut self) -> Result<Repeat, Failure> {
        if !self.eat('*') {
            return Ok(Repeat::Once);
        }
        let start = self.at;
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.at += 1;
        }
        if start == self.at {
            return Ok(Repeat::PerLine);
        }
        let times = self.source[start..self.at].parse().map_err(|_| Failure::TooLarge)?;
        Ok(Repeat::Times(times))
    }

    fn text(&mut self) -> Result<String, Failure> {
        let mut text = String::new();
        let mut open = 0;
        while let Some(c) = self.peek() {
            self.at += c.len_utf8();
            match c {
                '\\' if self.peek().is_some_and(|c| "{}\\".contains(c)) => {
                    text.extend(self.peek());
                    self.at += 1;
                    continue;
                }
                '}' if open == 0 => return Ok(text),
                _ => open += i32::from(c == '{') - i32::from(c == '}'),
            }
            text.push(c);
        }
        Err(Failure::Invalid)
    }

    fn attributes(&mut self, list: &mut Attributes) -> Result<(), Failure> {
        loop {
            while self.peek().is_some_and(char::is_whitespace) {
                self.at += self.peek().map_or(0, char::len_utf8);
            }
            if self.eat(']') {
                return Ok(());
            }
            let start = self.at;
            while let Some(c) = self.peek()
                && !c.is_whitespace()
                && !"=]\"'".contains(c)
            {
                self.at += c.len_utf8();
            }
            let name = self.source[start..self.at].to_owned();
            if name.is_empty() {
                return Err(Failure::Invalid);
            }
            let value = if self.eat('=') { Some(self.value()?) } else { None };
            let entry = match (name.strip_suffix('.'), value) {
                (Some(flag), None) if !flag.is_empty() => (flag.to_owned(), None),
                (_, value) => (name, Some(value.unwrap_or_default())),
            };
            set(list, entry);
        }
    }

    fn value(&mut self) -> Result<String, Failure> {
        let quote = self.peek().filter(|c| matches!(c, '"' | '\''));
        self.at += quote.map_or(0, char::len_utf8);
        let start = self.at;
        while let Some(c) = self.peek() {
            let ends = quote.map_or(c.is_whitespace() || c == ']', |quote| c == quote);
            if ends {
                let value = self.source[start..self.at].to_owned();
                self.at += quote.map_or(0, char::len_utf8);
                return Ok(value);
            }
            self.at += c.len_utf8();
        }
        Err(Failure::Invalid)
    }
}

fn set(list: &mut Attributes, entry: (String, Option<String>)) {
    match list.iter_mut().find(|(name, _)| *name == entry.0) {
        Some(known) => known.1 = entry.1,
        None => list.push(entry),
    }
}

impl Node {
    fn new(group: bool) -> Self {
        Self {
            name: String::new(),
            attributes: Vec::new(),
            text: None,
            repeat: Repeat::Once,
            group,
            children: Vec::new(),
        }
    }
}

#[derive(Default)]
struct Element {
    name: String,
    attributes: Attributes,
    text: String,
    children: Vec<Element>,
}

struct Builder<'a> {
    nodes: &'a [Node],
    dialect: Dialect,
    lines: Vec<&'a str>,
    content: Option<&'a str>,
    placed: bool,
    count: usize,
    bytes: usize,
}

#[derive(Clone, Copy)]
struct Turn<'a> {
    index: usize,
    total: usize,
    content: Option<&'a str>,
}

fn alias(name: &str) -> (&str, Vec<(&str, &str)>) {
    let (base, kind) = name.split_once(':').unwrap_or((name, ""));
    match (base, kind) {
        ("a", "mail") => ("a", vec![("href", "mailto:")]),
        ("a", "tel") => ("a", vec![("href", "tel:")]),
        ("a", "") => ("a", vec![("href", "")]),
        ("img", "") => ("img", vec![("src", ""), ("alt", "")]),
        ("link", "" | "css") => ("link", vec![("rel", "stylesheet"), ("href", "")]),
        ("link", "icon") => ("link", vec![("rel", "icon"), ("href", "")]),
        ("script", "src") => ("script", vec![("src", "")]),
        ("meta", "utf") => ("meta", vec![("charset", "utf-8")]),
        ("meta", "vp") => (
            "meta",
            vec![("name", "viewport"), ("content", "width=device-width, initial-scale=1")],
        ),
        ("input", "") => ("input", vec![("type", "text")]),
        (
            "input",
            "text" | "email" | "password" | "search" | "tel" | "url" | "number" | "range" | "date" | "time" | "month"
            | "week" | "color" | "file" | "hidden" | "checkbox" | "radio" | "submit" | "reset" | "button",
        ) => ("input", vec![("type", kind)]),
        ("button" | "btn", "submit" | "reset" | "button") => ("button", vec![("type", kind)]),
        ("btn", "") => ("button", vec![]),
        ("form", "") => ("form", vec![("action", "")]),
        ("form", "get" | "post") => ("form", vec![("action", ""), ("method", kind)]),
        ("label", "") => ("label", vec![("for", "")]),
        ("iframe", "") => ("iframe", vec![("src", "")]),
        ("select", "") => ("select", vec![("name", ""), ("id", "")]),
        ("option", "") => ("option", vec![("value", "")]),
        ("textarea", "") => ("textarea", vec![("name", ""), ("id", "")]),
        ("video" | "audio" | "source", "") => (base, vec![("src", "")]),
        ("bq", "") => ("blockquote", vec![]),
        ("sect", "") => ("section", vec![]),
        ("art", "") => ("article", vec![]),
        ("hdr", "") => ("header", vec![]),
        ("ftr", "") => ("footer", vec![]),
        ("fig", "") => ("figure", vec![]),
        ("figc", "") => ("figcaption", vec![]),
        ("str", "") => ("strong", vec![]),
        ("opt", "") => ("option", vec![("value", "")]),
        ("tarea", "") => ("textarea", vec![("name", ""), ("id", "")]),
        _ => (name, vec![]),
    }
}

fn implicit(parent: &str, dialect: Dialect) -> &'static str {
    match parent {
        _ if dialect == Dialect::Xml => "item",
        "ul" | "ol" | "menu" => "li",
        "table" | "tbody" | "thead" | "tfoot" => "tr",
        "tr" => "td",
        "select" | "optgroup" | "datalist" => "option",
        "dl" => "dt",
        "colgroup" => "col",
        "video" | "audio" => "source",
        "picture" => "source",
        name if INLINE.contains(&name) => "span",
        "p" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => "span",
        _ => "div",
    }
}

fn deepest(element: &mut Element) -> &mut Element {
    if element.children.is_empty() {
        element
    } else {
        let last = element.children.len() - 1;
        deepest(&mut element.children[last])
    }
}

impl<'a> Builder<'a> {
    fn fill(&mut self, text: &str, turn: Turn) -> String {
        let mut filled = String::new();
        let mut rest = text;
        while let Some(at) = rest.find('$') {
            if rest[..at].ends_with('\\') {
                filled.push_str(&rest[..at - 1]);
                filled.push('$');
                rest = &rest[at + 1..];
                continue;
            }
            filled.push_str(&rest[..at]);
            rest = &rest[at..];
            if let (Some(after), Some(content)) = (rest.strip_prefix("$#"), turn.content) {
                self.placed = true;
                filled.push_str(content);
                rest = after;
                continue;
            }
            let width = rest.bytes().take_while(|b| *b == b'$').count();
            rest = &rest[width..];
            let mut down = false;
            let mut first = 1;
            if let Some(after) = rest.strip_prefix('@') {
                down = after.starts_with('-');
                let after = after.strip_prefix('-').unwrap_or(after);
                let digits = after.bytes().take_while(u8::is_ascii_digit).count();
                if down || digits > 0 {
                    first = after[..digits].parse::<usize>().unwrap_or(1);
                    rest = &after[digits..];
                }
            }
            let step = if down { turn.total - 1 - turn.index } else { turn.index };
            let number = first.saturating_add(step);
            filled.push_str(&format!("{number:0width$}"));
        }
        filled.push_str(rest);
        self.bytes += filled.len();
        filled
    }

    fn build(&mut self, ids: &[usize], parent: &str, turn: Turn<'a>, into: &mut Vec<Element>) -> Result<(), Failure> {
        for id in ids {
            let node = &self.nodes[*id];
            let times = match node.repeat {
                Repeat::Once => 1,
                Repeat::Times(times) => times,
                Repeat::PerLine => self.lines.len().max(1),
            };
            for index in 0..times {
                let mut now = turn;
                if node.repeat != Repeat::Once {
                    (now.index, now.total) = (index, times);
                }
                let line = self
                    .lines
                    .get(index)
                    .copied()
                    .filter(|_| node.repeat == Repeat::PerLine);
                now.content = line.or(now.content);
                let placed = self.placed;
                if line.is_some() {
                    self.placed = false;
                }
                let from = into.len();
                if node.group {
                    self.build(&node.children, parent, now, into)?;
                } else {
                    let element = self.element(node, parent, now)?;
                    into.push(element);
                }
                if let Some(line) = line {
                    if !self.placed
                        && let Some(last) = into[from..].last_mut()
                    {
                        deepest(last).text.push_str(line);
                        self.bytes += line.len();
                    }
                    self.placed = true;
                } else {
                    self.placed |= placed;
                }
            }
        }
        Ok(())
    }

    fn element(&mut self, node: &Node, parent: &str, turn: Turn<'a>) -> Result<Element, Failure> {
        self.count += 1;
        if self.count > MAX_ELEMENTS || self.bytes > MAX_BYTES {
            return Err(Failure::TooLarge);
        }
        let given = self.fill(&node.name, turn);
        let mut element = Element::default();
        let words = given.strip_prefix("lorem").and_then(|digits| match digits {
            "" => Some(30),
            digits => digits.parse::<usize>().ok().filter(|count| *count <= 10_000),
        });
        if let Some(words) = words {
            element.text = lorem::text(words, self.count);
            self.bytes += element.text.len();
            if node.repeat != Repeat::Once || !node.attributes.is_empty() {
                element.name = implicit(parent, self.dialect).into();
            }
        } else if self.dialect != Dialect::Xml {
            let (name, defaults) = alias(&given);
            element.name = name.into();
            let defaults = defaults.into_iter();
            element.attributes = defaults
                .map(|(name, value)| (name.into(), Some(value.into())))
                .collect();
        } else {
            element.name = given;
        }
        let bare = node.text.is_some() && node.attributes.is_empty();
        if element.name.is_empty() && words.is_none() && !bare {
            element.name = implicit(parent, self.dialect).into();
        }
        for (name, value) in &node.attributes {
            let name = self.fill(name, turn);
            let value = value.as_ref().map(|value| self.fill(value, turn));
            set(&mut element.attributes, (name, value));
        }
        if let Some(text) = &node.text {
            element.text.push_str(&self.fill(text, turn));
        }
        let inside = if element.name.is_empty() { parent } else { &element.name };
        let mut children = Vec::new();
        self.build(&node.children, inside, turn, &mut children)?;
        element.children = children;
        Ok(element)
    }
}

struct Printer<'a> {
    layout: &'a Layout<'a>,
    text: String,
    caret: Option<usize>,
}

impl Printer<'_> {
    fn is_block(&self, element: &Element) -> bool {
        if element.name.is_empty() {
            return element.text.contains('\n') || element.children.iter().any(|child| self.is_block(child));
        }
        self.layout.dialect == Dialect::Xml
            || !INLINE.contains(&element.name.as_str())
            || self.breaks(&element.children)
            || element.text.contains('\n')
    }

    fn breaks(&self, list: &[Element]) -> bool {
        list.iter().filter(|element| !element.name.is_empty()).count() > 2 || list.iter().any(|e| self.is_block(e))
    }

    fn line(&mut self, depth: usize) {
        self.text.push('\n');
        self.text.push_str(self.layout.indent);
        for _ in 0..depth {
            self.text.push_str(self.layout.unit);
        }
    }

    fn list(&mut self, list: &[Element], depth: usize) {
        let breaks = self.breaks(list);
        for (index, element) in list.iter().enumerate() {
            if index > 0 && breaks {
                self.line(depth);
            }
            self.element(element, depth);
        }
    }

    fn lines(&mut self, text: &str, depth: usize) {
        for (index, line) in text.lines().enumerate() {
            if index > 0 {
                self.line(depth);
            }
            self.text.push_str(line);
        }
    }

    fn element(&mut self, element: &Element, depth: usize) {
        let dialect = self.layout.dialect;
        if element.name.is_empty() {
            self.lines(&element.text, depth);
            if self.breaks(&element.children) && !element.text.is_empty() {
                self.line(depth);
            }
            return self.list(&element.children, depth);
        }
        self.text.push('<');
        self.text.push_str(&element.name);
        for (name, value) in &element.attributes {
            let name = match (dialect, name.as_str()) {
                (Dialect::Jsx, "class") => "className",
                (Dialect::Jsx, "for") => "htmlFor",
                (_, name) => name,
            };
            self.text.push(' ');
            self.text.push_str(name);
            let value = match value {
                None if dialect != Dialect::Xml => continue,
                value => value.as_deref().unwrap_or(name),
            };
            if dialect == Dialect::Jsx && value.starts_with('{') && value.ends_with('}') {
                self.text.push('=');
                self.text.push_str(value);
                continue;
            }
            self.text.push_str("=\"");
            if value.is_empty() {
                self.caret.get_or_insert(self.text.len());
            }
            self.text.push_str(&value.replace('"', "&quot;"));
            self.text.push('"');
        }
        if dialect != Dialect::Xml && VOID.contains(&element.name.as_str()) {
            self.text.push_str(if dialect == Dialect::Jsx { " />" } else { ">" });
            return;
        }
        self.text.push('>');
        let block = self.breaks(&element.children);
        let tall = element.text.contains('\n');
        if element.text.is_empty() && element.children.is_empty() {
            self.caret.get_or_insert(self.text.len());
        }
        if (block && !element.text.is_empty()) || tall {
            self.line(depth + 1);
        }
        self.lines(&element.text, depth + 1);
        if block {
            self.line(depth + 1);
        }
        self.list(&element.children, depth + 1);
        if block || tall {
            self.line(depth);
        }
        self.text.push_str("</");
        self.text.push_str(&element.name);
        self.text.push('>');
    }
}

pub fn expand(source: &str, content: Option<&str>, layout: &Layout) -> Result<Output, Failure> {
    let skeleton = "html[lang=en]>(head>meta:utf+meta:vp+title)+body";
    let document = matches!(source, "!" | "html:5") && layout.dialect == Dialect::Html;
    let source = if document { skeleton } else { source };
    let mut parser = Parser {
        source,
        at: 0,
        nodes: vec![Node::new(true)],
    };
    parser.level(0, 0)?;
    let lines = content.unwrap_or_default().lines().map(str::trim);
    let mut builder = Builder {
        nodes: &parser.nodes,
        dialect: layout.dialect,
        lines: lines.filter(|line| !line.is_empty()).collect(),
        content,
        placed: false,
        count: 0,
        bytes: 0,
    };
    let turn = Turn {
        index: 0,
        total: 1,
        content: builder.content,
    };
    let mut elements = Vec::new();
    builder.build(&parser.nodes[0].children, "", turn, &mut elements)?;
    if let (Some(content), false, Some(last)) = (content, builder.placed, elements.last_mut()) {
        deepest(last).text.push_str(content);
    }
    let mut printer = Printer {
        layout,
        text: String::new(),
        caret: None,
    };
    if document {
        printer.text.push_str("<!DOCTYPE html>");
        printer.line(0);
    }
    printer.list(&elements, 0);
    Ok(Output {
        text: printer.text,
        caret: printer.caret,
    })
}

pub fn before(line: &str) -> &str {
    let mut start = line.len();
    let mut open = 0;
    while let Some(c) = line[..start].chars().next_back() {
        let at = start - c.len_utf8();
        let left = &line[..at];
        start = match c {
            '}' | ']' => {
                let pair = if c == '}' { '{' } else { '[' };
                match left.rfind(pair) {
                    Some(at) => at,
                    None => break,
                }
            }
            ')' => {
                open += 1;
                at
            }
            '(' if open > 0 => {
                open -= 1;
                at
            }
            '>' if closes_tag(left) => break,
            _ if c.is_alphanumeric() || "-_:$@.#*+>^!".contains(c) => at,
            _ => break,
        };
    }
    line[start..].trim_start_matches(['+', '>', '^', '*', '-', '@', ':'])
}

fn closes_tag(left: &str) -> bool {
    let Some(at) = left.rfind(['<', '>']) else { return false };
    let after = &left[at + 1..];
    left[at..].starts_with('<') && after.starts_with(|c: char| c.is_alphabetic() || matches!(c, '/' | '!' | '?'))
        || left.ends_with(['-', '=', '?'])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(source: &str) -> String {
        wrap(source, None, Dialect::Html).unwrap()
    }

    fn wrap(source: &str, content: Option<&str>, dialect: Dialect) -> Result<String, Failure> {
        let layout = Layout {
            dialect,
            indent: "",
            unit: "  ",
        };
        expand(source, content, &layout).map(|output| output.text)
    }

    #[test]
    fn structure() {
        assert_eq!(
            run("ul>li.item$*3>a[href=#]{Text}"),
            "<ul>\n  <li class=\"item1\"><a href=\"#\">Text</a></li>\n  <li class=\"item2\"><a href=\"#\">Text</a></li>\n  <li class=\"item3\"><a href=\"#\">Text</a></li>\n</ul>"
        );
        assert_eq!(run("p>b^p+br"), "<p><b></b></p>\n<p></p>\n<br>");
        assert_eq!(run("(div>p)*2"), "<div>\n  <p></p>\n</div>\n<div>\n  <p></p>\n</div>");
        assert_eq!(run("#a.b.c"), "<div id=\"a\" class=\"b c\"></div>");
        assert_eq!(
            run("table>.r>.c"),
            "<table>\n  <tr class=\"r\">\n    <td class=\"c\"></td>\n  </tr>\n</table>"
        );
    }

    #[test]
    fn numbering_text_and_attributes() {
        assert_eq!(run("i.a$$@-*2"), "<i class=\"a02\"></i><i class=\"a01\"></i>");
        assert_eq!(run("i{$@5}*2"), "<i>5</i><i>6</i>");
        assert_eq!(run("i{\\$ {x}}"), "<i>$ {x}</i>");
        assert_eq!(run("p{Hi }>b{you}"), "<p>Hi <b>you</b></p>");
        assert_eq!(
            run("input[disabled. title=\"a b\"]"),
            "<input type=\"text\" disabled title=\"a b\">"
        );
        assert_eq!(run("p>lorem4").split_whitespace().count(), 4);
    }

    #[test]
    fn dialects_and_wrapping() {
        assert_eq!(
            wrap("br+a.x", None, Dialect::Jsx).unwrap(),
            "<br /><a href=\"\" className=\"x\"></a>"
        );
        assert_eq!(wrap("a>br", None, Dialect::Xml).unwrap(), "<a>\n  <br></br>\n</a>");
        assert_eq!(
            wrap("ul>li*", Some("one\n two\n"), Dialect::Html).unwrap(),
            "<ul>\n  <li>one</li>\n  <li>two</li>\n</ul>"
        );
        assert_eq!(
            wrap("a[href=$#]>b", Some("x"), Dialect::Html).unwrap(),
            "<a href=\"x\"><b></b></a>"
        );
        assert_eq!(
            wrap("div>p", Some("a\nb"), Dialect::Html).unwrap(),
            "<div>\n  <p>\n    a\n    b\n  </p>\n</div>"
        );
    }

    #[test]
    fn caret_and_skeleton() {
        let layout = Layout {
            dialect: Dialect::Html,
            indent: "\t",
            unit: "\t",
        };
        let made = expand("p>a", None, &layout).unwrap();
        assert_eq!(&made.text[..made.caret.unwrap()], "<p><a href=\"");
        let made = expand("!", None, &layout).unwrap();
        assert!(
            made.text
                .starts_with("<!DOCTYPE html>\n\t<html lang=\"en\">\n\t\t<head>\n")
        );
        assert!(made.text[..made.caret.unwrap()].ends_with("<title>"));
    }

    #[test]
    fn invalid_input() {
        for bad in [
            "",
            "a>",
            "a[b",
            "a{b",
            "(a",
            "a)",
            "()",
            "a[=]",
            "é[é",
            "a*99999999999999999999",
            "a,b",
        ] {
            assert!(wrap(bad, None, Dialect::Html).is_err(), "{bad}");
        }
        assert_eq!(wrap("a*9999", None, Dialect::Html), Err(Failure::TooLarge));
        assert_eq!(wrap("(a*99)*99", None, Dialect::Html), Err(Failure::TooLarge));
        assert!(wrap(&"(".repeat(9999), None, Dialect::Html).is_err());
        assert_eq!(run("a*0"), "");
    }

    #[test]
    fn finds_the_abbreviation() {
        for (line, found) in [
            ("  ul>li*3", "ul>li*3"),
            ("<p>ul>li", "ul>li"),
            ("text a[b=\"c d\"]{e f}", "a[b=\"c d\"]{e f}"),
            ("<b class=\"x\">!", "!"),
            ("x (a+b)*2", "(a+b)*2"),
            ("x(a", "a"),
            ("é ", ""),
            ("a <br/>", ""),
        ] {
            assert_eq!(before(line), found, "{line}");
        }
    }
}
