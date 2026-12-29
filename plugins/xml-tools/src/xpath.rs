use crate::scan::{Attribute, Kind, Scan, Token, decode};
use std::ops::Range;

pub struct Node {
    kind: Kind,
    token: usize,
    parent: usize,
    next: usize,
    end: usize,
}

pub struct Tree<'a> {
    text: &'a str,
    tokens: &'a [Token],
    fields: &'a [Attribute],
    nodes: Vec<Node>,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Hit {
    Node(usize),
    Attribute(usize, usize),
}

#[derive(Clone, PartialEq, Debug)]
enum Test {
    Name(String),
    AnyElement,
    AnyNode,
    Text,
    Comment,
    Attribute(Option<String>),
    Current,
    Parent,
}

#[derive(Clone, PartialEq, Debug)]
enum Predicate {
    Position(usize),
    Last,
    Exists(Test),
    Compare { test: Test, value: String, equal: bool },
}

#[derive(Clone, PartialEq, Debug)]
struct Step {
    deep: bool,
    test: Test,
    predicates: Vec<Predicate>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Path {
    absolute: bool,
    steps: Vec<Step>,
}

struct Parser<'a> {
    source: &'a str,
    at: usize,
}

type Parsed<T> = Result<T, usize>;

impl Path {
    pub fn parse(source: &str) -> Parsed<Self> {
        let mut parser = Parser { source, at: 0 };
        parser.spaces();
        let absolute = parser.rest().starts_with('/');
        let mut steps = Vec::new();
        let mut deep = parser.eat("//");
        if !deep && parser.eat("/") {
            parser.spaces();
            if parser.rest().is_empty() {
                return Ok(Self { absolute, steps });
            }
        }
        loop {
            steps.push(parser.step(deep)?);
            parser.spaces();
            deep = parser.eat("//");
            if !deep && !parser.eat("/") {
                break;
            }
        }
        match parser.rest().is_empty() {
            true => Ok(Self { absolute, steps }),
            false => Err(parser.at),
        }
    }
}

impl Parser<'_> {
    fn rest(&self) -> &str {
        &self.source[self.at..]
    }

    fn spaces(&mut self) {
        let rest = self.rest();
        self.at += rest.len() - rest.trim_start().len();
    }

    fn eat(&mut self, wanted: &str) -> bool {
        let found = self.rest().starts_with(wanted);
        if found {
            self.at += wanted.len();
        }
        found
    }

    fn name(&mut self) -> Parsed<String> {
        let rest = self.rest();
        let allowed = |c: char| c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | ':');
        let end = rest.find(|c| !allowed(c)).unwrap_or(rest.len());
        let name = rest[..end].to_owned();
        let valid = name.starts_with(|c: char| c.is_alphabetic() || c == '_') && !name.contains("::");
        if !valid {
            return Err(self.at);
        }
        self.at += end;
        Ok(name)
    }

    fn test(&mut self) -> Parsed<Test> {
        self.spaces();
        if self.eat("..") {
            return Ok(Test::Parent);
        }
        if self.eat(".") {
            return Ok(Test::Current);
        }
        if self.eat("@") {
            return Ok(Test::Attribute(if self.eat("*") { None } else { Some(self.name()?) }));
        }
        if self.eat("*") {
            return Ok(Test::AnyElement);
        }
        let start = self.at;
        let name = self.name()?;
        if !self.eat("()") {
            return Ok(Test::Name(name));
        }
        match name.as_str() {
            "text" => Ok(Test::Text),
            "node" => Ok(Test::AnyNode),
            "comment" => Ok(Test::Comment),
            _ => Err(start),
        }
    }

    fn step(&mut self, deep: bool) -> Parsed<Step> {
        let test = self.test()?;
        let mut predicates = Vec::new();
        loop {
            self.spaces();
            if !self.eat("[") {
                break;
            }
            predicates.push(self.predicate()?);
            self.spaces();
            if !self.eat("]") {
                return Err(self.at);
            }
        }
        Ok(Step { deep, test, predicates })
    }

    fn predicate(&mut self) -> Parsed<Predicate> {
        self.spaces();
        if self.eat("last()") {
            return Ok(Predicate::Last);
        }
        let rest = self.rest();
        let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        if digits > 0 {
            let position = rest[..digits].parse().map_err(|_| self.at)?;
            self.at += digits;
            return Ok(Predicate::Position(position));
        }
        let test = self.test()?;
        self.spaces();
        let equal = !self.eat("!=");
        if equal && !self.eat("=") {
            return Ok(Predicate::Exists(test));
        }
        self.spaces();
        let start = self.at;
        let quote = match self.rest().chars().next() {
            Some(c @ ('"' | '\'')) => c,
            Some(c) if c.is_ascii_digit() || c == '-' => {
                let rest = self.rest();
                let end = rest.find([']', ' ']).unwrap_or(rest.len());
                let value = rest[..end].to_owned();
                self.at += end;
                return Ok(Predicate::Compare { test, value, equal });
            }
            _ => return Err(start),
        };
        let rest = &self.source[start + 1..];
        let end = rest.find(quote).ok_or(start)?;
        let value = rest[..end].to_owned();
        self.at = start + 1 + end + 1;
        Ok(Predicate::Compare { test, value, equal })
    }
}

pub fn nodes(text: &str, tokens: &[Token]) -> Vec<Node> {
    let mut nodes = Vec::with_capacity(tokens.len() / 2 + 1);
    nodes.push(Node {
        kind: Kind::Doctype,
        token: 0,
        parent: 0,
        next: usize::MAX,
        end: text.len(),
    });
    let mut parent = 0;
    for (index, token) in tokens.iter().enumerate() {
        let id = nodes.len();
        if token.kind == Kind::Close {
            nodes[parent].end = token.range.end;
            nodes[parent].next = id;
            parent = nodes[parent].parent;
            continue;
        }
        let outside = token.kind == Kind::Text && parent == 0;
        if outside || matches!(token.kind, Kind::Doctype | Kind::Instruction) {
            continue;
        }
        let opens = token.kind == Kind::Open;
        nodes.push(Node {
            kind: token.kind,
            token: index,
            parent,
            next: if opens { usize::MAX } else { id + 1 },
            end: if opens { text.len() } else { token.range.end },
        });
        if opens {
            parent = id;
        }
    }
    nodes
}

impl<'a> Tree<'a> {
    pub fn new(text: &'a str, scan: &'a Scan) -> Self {
        Self::with(text, scan, nodes(text, &scan.tokens))
    }

    pub fn with(text: &'a str, scan: &'a Scan, nodes: Vec<Node>) -> Self {
        Self {
            text,
            tokens: &scan.tokens,
            fields: &scan.attributes,
            nodes,
        }
    }

    pub fn into_nodes(self) -> Vec<Node> {
        self.nodes
    }

    fn after(&self, node: usize) -> usize {
        self.nodes[node].next.min(self.nodes.len())
    }

    fn children(&self, node: usize) -> impl Iterator<Item = usize> {
        let end = self.after(node);
        let mut next = node + 1;
        std::iter::from_fn(move || {
            let child = (next < end).then_some(next)?;
            next = self.after(child);
            Some(child)
        })
    }

    fn is_element(&self, node: usize) -> bool {
        matches!(self.nodes[node].kind, Kind::Open | Kind::Empty)
    }

    fn name(&self, node: usize) -> &str {
        match self.is_element(node) {
            true => &self.text[self.tokens[self.nodes[node].token].name.clone()],
            false => "",
        }
    }

    fn attributes(&self, node: usize) -> &[Attribute] {
        match self.is_element(node) {
            true => &self.fields[self.tokens[self.nodes[node].token].attributes.clone()],
            false => &[],
        }
    }

    pub fn range(&self, hit: Hit) -> Range<usize> {
        match hit {
            Hit::Node(0) => 0..self.text.len(),
            Hit::Node(node) => self.tokens[self.nodes[node].token].range.start..self.nodes[node].end,
            Hit::Attribute(node, index) => self.attributes(node)[index].range(),
        }
    }

    pub fn element_at(&self, offset: usize) -> usize {
        let start = |node: &Node| self.tokens[node.token].range.start;
        let mut node = self.nodes[1..].partition_point(|node| start(node) <= offset);
        while node != 0 && !(self.is_element(node) && offset < self.nodes[node].end) {
            node = self.nodes[node].parent;
        }
        node
    }

    pub fn path(&self, offset: usize) -> String {
        let mut node = self.element_at(offset);
        let mut parts = Vec::new();
        let attribute = self.attributes(node).iter().find(|a| {
            let range = a.range();
            range.start <= offset && offset < range.end
        });
        if let Some(attribute) = attribute {
            parts.push(format!("@{}", &self.text[attribute.name.clone()]));
        }
        while node != 0 {
            let parent = self.nodes[node].parent;
            let name = self.name(node);
            let same = self.children(parent).filter(|other| self.name(*other) == name);
            let (mut before, mut count) = (0, 0);
            for other in same {
                count += 1;
                before += usize::from(other <= node);
            }
            parts.push(match count {
                1 => name.to_owned(),
                _ => format!("{name}[{before}]"),
            });
            node = parent;
        }
        parts.reverse();
        parts.iter().map(|part| format!("/{part}")).collect()
    }

    fn collect_text(&self, node: usize, limit: usize) -> String {
        let token = &self.tokens[self.nodes[node].token];
        let raw = &self.text[token.range.clone()];
        match self.nodes[node].kind {
            Kind::Text => return decode(raw),
            Kind::Cdata => return raw[9..raw.len() - 3].to_owned(),
            Kind::Comment => return raw[4..raw.len() - 3].to_owned(),
            _ => {}
        }
        let mut out = String::new();
        for child in node + 1..self.after(node) {
            if out.len() > limit {
                break;
            }
            if matches!(self.nodes[child].kind, Kind::Text | Kind::Cdata) {
                out.push_str(&self.collect_text(child, limit));
            }
        }
        out
    }

    fn matches(&self, node: usize, test: &Test) -> bool {
        let kind = self.nodes[node].kind;
        match test {
            Test::Name(name) => self.is_element(node) && self.name(node) == name,
            Test::AnyElement => self.is_element(node),
            Test::AnyNode => true,
            Test::Text => matches!(kind, Kind::Text | Kind::Cdata),
            Test::Comment => kind == Kind::Comment,
            _ => false,
        }
    }

    fn select(&self, from: Hit, test: &Test) -> Vec<Hit> {
        let mut found = Vec::new();
        self.collect(from, test, &mut found);
        found
    }

    fn collect(&self, from: Hit, test: &Test, found: &mut Vec<Hit>) {
        let node = match (from, test) {
            (_, Test::Current) => return found.push(from),
            (Hit::Attribute(node, _), Test::Parent) => return found.push(Hit::Node(node)),
            (Hit::Attribute(..), _) => return,
            (Hit::Node(node), _) => node,
        };
        match test {
            Test::Parent if node == 0 => {}
            Test::Parent => found.push(Hit::Node(self.nodes[node].parent)),
            Test::Attribute(name) => {
                let wanted = |a: &Attribute| name.as_ref().is_none_or(|n| self.text[a.name.clone()] == **n);
                let all = self.attributes(node).iter().enumerate();
                found.extend(
                    all.filter(|(_, a)| wanted(a))
                        .map(|(index, _)| Hit::Attribute(node, index)),
                );
            }
            _ => found.extend(self.children(node).filter(|c| self.matches(*c, test)).map(Hit::Node)),
        }
    }

    fn equals(&self, hit: Hit, value: &str) -> bool {
        match hit {
            Hit::Node(node) => self.collect_text(node, value.len()) == value,
            Hit::Attribute(node, index) => decode(&self.text[self.attributes(node)[index].value.clone()]) == value,
        }
    }

    fn holds(&self, hit: Hit, position: usize, count: usize, predicate: &Predicate) -> bool {
        match predicate {
            Predicate::Position(wanted) => position == *wanted,
            Predicate::Last => position == count,
            Predicate::Exists(test) => !self.select(hit, test).is_empty(),
            Predicate::Compare { test, value, equal } => {
                let mut found = self.select(hit, test).into_iter();
                found.any(|hit| self.equals(hit, value) == *equal)
            }
        }
    }

    fn descendants(&self, from: &[Hit]) -> Vec<Hit> {
        let mut found = Vec::new();
        let mut next = 0;
        for hit in from {
            let Hit::Node(node) = *hit else {
                found.push(*hit);
                continue;
            };
            let end = self.after(node);
            found.extend((node.max(next)..end).map(Hit::Node));
            next = end.max(next);
        }
        found
    }

    pub fn find(&self, path: &Path, context: usize) -> Vec<Hit> {
        let mut current = vec![Hit::Node(if path.absolute { 0 } else { context })];
        for step in &path.steps {
            if step.deep {
                current = self.descendants(&current);
            }
            let mut next = Vec::new();
            let mut found = Vec::new();
            for hit in &current {
                self.collect(*hit, &step.test, &mut found);
                for predicate in &step.predicates {
                    let count = found.len();
                    let mut position = 0;
                    found.retain(|hit| {
                        position += 1;
                        self.holds(*hit, position, count, predicate)
                    });
                }
                next.append(&mut found);
            }
            next.sort_by_key(|hit| match hit {
                Hit::Node(node) => (*node, 0),
                Hit::Attribute(node, index) => (*node, index + 1),
            });
            next.dedup();
            current = next;
        }
        current
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::scan;

    const TEXT: &str = "<shop><book id='1' lang=\"it\"><title>Uno &amp; due</title><price>5</price></book>\
                        <!--c--><book id='2'><title><![CDATA[Tre]]></title><x><book id='3'/></x></book><cd/></shop>";

    fn find(path: &str) -> Vec<String> {
        find_from(path, 0)
    }

    fn find_from(path: &str, offset: usize) -> Vec<String> {
        let scan = scan(TEXT, false);
        let tree = Tree::new(TEXT, &scan);
        let hits = tree.find(&Path::parse(path).unwrap(), tree.element_at(offset));
        let cut = |text: &str| text.chars().take(13).collect();
        hits.into_iter().map(|hit| cut(&TEXT[tree.range(hit)])).collect()
    }

    #[test]
    fn follows_paths() {
        assert_eq!(find("/shop/book"), ["<book id='1' ", "<book id='2'>"]);
        assert_eq!(find("//book").len(), 3);
        assert_eq!(find("//book[1]"), ["<book id='1' ", "<book id='3'/"]);
        assert_eq!(find("/shop/book[last()]/title/text()"), ["<![CDATA[Tre]"]);
        assert_eq!(find("//@id"), ["id='1'", "id='2'", "id='3'"]);
        assert_eq!(find("/shop/*[3]"), ["<cd/>"]);
        assert_eq!(find("//book[@lang='it']/price"), ["<price>5</pri"]);
        assert_eq!(find("//book[title = \"Uno & due\"][@lang]/@*").len(), 2);
        assert_eq!(find("//title[.='Tre']/../@id"), ["id='2'"]);
        assert_eq!(find("//comment()"), ["<!--c-->"]);
        assert_eq!(find("//book[@id!='1']//book").len(), 1);
        assert_eq!(find("/").len(), 1);
        assert_eq!(find("/nothing"), Vec::<String>::new());
    }

    #[test]
    fn relative_paths_start_at_the_caret() {
        let caret = TEXT.find("Uno").unwrap();
        assert_eq!(find_from("../price", caret), ["<price>5</pri"]);
        assert_eq!(find_from("text()", caret), ["Uno &amp; due"]);
    }

    #[test]
    fn refuses_what_it_does_not_know() {
        for path in [
            "",
            "//",
            "/a[",
            "/a[b>1]",
            "ancestor::a",
            "count(//a)",
            "/a | /b",
            "/a[@b='x]",
            "/a[position()=1]",
        ] {
            assert!(Path::parse(path).is_err(), "{path}");
        }
        assert_eq!(Path::parse("/a[b>1]"), Err(4));
    }

    #[test]
    fn names_the_place_of_the_caret() {
        let scan = scan(TEXT, false);
        let tree = Tree::new(TEXT, &scan);
        let at = |needle: &str| tree.path(TEXT.find(needle).unwrap());
        assert_eq!(at("Tre"), "/shop/book[2]/title");
        assert_eq!(at("lang"), "/shop/book[1]/@lang");
        assert_eq!(at("<cd"), "/shop/cd");
        assert_eq!(tree.path(TEXT.len()), "");
        assert_eq!(Tree::new("", &Scan::default()).path(0), "");
    }
}
