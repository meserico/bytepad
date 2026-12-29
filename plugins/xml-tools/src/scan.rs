use std::{collections::HashSet, ops::Range};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Text,
    Comment,
    Cdata,
    Instruction,
    Doctype,
    Open,
    Empty,
    Close,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Attribute {
    pub name: Range<usize>,
    pub value: Range<usize>,
    pub breaks: bool,
}

impl Attribute {
    pub fn range(&self) -> Range<usize> {
        self.name.start..self.value.end + 1
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Token {
    pub kind: Kind,
    pub range: Range<usize>,
    pub name: Range<usize>,
    pub attributes: Range<usize>,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Fault {
    Unclosed(String),
    Mismatch { expected: String, name: String },
    UnexpectedClose(String),
    Syntax,
    Unfinished,
    Quotes,
    Repeated(String),
    Entity,
    Roots,
    Declaration,
    Large,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Problem {
    pub at: usize,
    pub fault: Fault,
}

#[derive(Default)]
pub struct Scan {
    pub tokens: Vec<Token>,
    pub attributes: Vec<Attribute>,
    pub problem: Option<Problem>,
}

const MAX_TOKENS: usize = 1_500_000;
const NAME: u8 = 2;
const START: u8 = 1;
const CLASSES: [u8; 256] = {
    let mut classes = [0; 256];
    let mut byte = 0;
    while byte < 256 {
        let c = byte as u8;
        if c.is_ascii_alphabetic() || c == b'_' || c == b':' || c >= 0x80 {
            classes[byte] = START | NAME;
        } else if c.is_ascii_digit() || c == b'-' || c == b'.' {
            classes[byte] = NAME;
        }
        byte += 1;
    }
    classes
};

fn starts_name(byte: u8) -> bool {
    CLASSES[usize::from(byte)] & START != 0
}

fn in_name(byte: u8) -> bool {
    CLASSES[usize::from(byte)] != 0
}

pub fn is_space(text: &str) -> bool {
    text.bytes().all(|b| matches!(b, b' ' | b'\t' | b'\r' | b'\n'))
}

pub fn scan(text: &str, fragment: bool) -> Scan {
    let mut scanner = Scanner {
        text,
        bytes: text.as_bytes(),
        at: 0,
        fragment,
        roots: 0,
        open: Vec::with_capacity(64),
        tokens: Vec::with_capacity(text.len() / 12 + 8),
        attributes: Vec::with_capacity(text.len() / 32 + 8),
        has_doctype: false,
    };
    let problem = scanner.run().err();
    Scan {
        tokens: scanner.tokens,
        attributes: scanner.attributes,
        problem,
    }
}

struct Scanner<'a> {
    text: &'a str,
    bytes: &'a [u8],
    at: usize,
    fragment: bool,
    roots: usize,
    open: Vec<Range<usize>>,
    tokens: Vec<Token>,
    attributes: Vec<Attribute>,
    has_doctype: bool,
}

type Step<T> = Result<T, Problem>;

#[cold]
fn fail<T>(at: usize, fault: Fault) -> Step<T> {
    Err(Problem { at, fault })
}

impl Scanner<'_> {
    fn peek(&self, ahead: usize) -> u8 {
        self.bytes.get(self.at + ahead).copied().unwrap_or(0)
    }

    fn run(&mut self) -> Step<()> {
        while self.at < self.bytes.len() {
            if self.tokens.len() >= MAX_TOKENS {
                return fail(self.at, Fault::Large);
            }
            if self.bytes[self.at] != b'<' {
                self.words()?;
            } else if self.peek(1) == b'/' {
                self.close()?;
            } else if !matches!(self.peek(1), b'!' | b'?') {
                self.tag()?;
            } else {
                self.special()?;
            }
        }
        self.finish()
    }

    fn finish(&mut self) -> Step<()> {
        if let Some(name) = self.open.pop() {
            return fail(name.start - 1, Fault::Unclosed(self.text[name].to_owned()));
        }
        if self.roots == 0 && !self.fragment {
            return fail(0, Fault::Roots);
        }
        Ok(())
    }

    fn push(&mut self, kind: Kind, start: usize, name: Range<usize>, attributes: Range<usize>) {
        self.tokens.push(Token {
            kind,
            range: start..self.at,
            name,
            attributes,
        });
    }

    fn words(&mut self) -> Step<()> {
        let start = self.at;
        let text = &self.text[start..];
        let text = &text[..text.find('<').unwrap_or(text.len())];
        if text.contains('&') {
            self.entities(start..start + text.len())?;
        }
        if text.contains(']') || self.open.is_empty() && !self.fragment {
            self.check_words(text, start)?;
        }
        self.at = start + text.len();
        self.push(Kind::Text, start, start..start, 0..0);
        Ok(())
    }

    #[inline(never)]
    fn check_words(&self, text: &str, start: usize) -> Step<()> {
        if let Some(found) = text.find("]]>") {
            return fail(start + found, Fault::Syntax);
        }
        if self.open.is_empty() && !self.fragment && !is_space(text) {
            return fail(start + text.len() - text.trim_start().len(), Fault::Syntax);
        }
        Ok(())
    }

    fn close(&mut self) -> Step<()> {
        let start = self.at;
        self.at += 2;
        let name = self.name()?;
        self.spaces();
        if self.peek(0) != b'>' {
            return self.misplaced();
        }
        self.at += 1;
        match self.open.pop() {
            Some(expected) if self.text[expected.clone()] == self.text[name.clone()] => {}
            expected => return self.wrong_close(start, expected, name),
        }
        self.push(Kind::Close, start, name, 0..0);
        Ok(())
    }

    #[inline(never)]
    fn wrong_close(&self, at: usize, expected: Option<Range<usize>>, name: Range<usize>) -> Step<()> {
        let name = self.text[name].to_owned();
        let Some(expected) = expected else {
            return fail(at, Fault::UnexpectedClose(name));
        };
        let expected = self.text[expected].to_owned();
        fail(at, Fault::Mismatch { expected, name })
    }

    #[inline(never)]
    fn misplaced<T>(&self) -> Step<T> {
        let ended = self.at >= self.bytes.len();
        fail(self.at, if ended { Fault::Unfinished } else { Fault::Syntax })
    }

    #[inline(never)]
    fn special(&mut self) -> Step<()> {
        let start = self.at;
        let rest = &self.text[start..];
        let mut name = start..start;
        let kind = if rest.starts_with("<!--") {
            self.until(4, "-->")?;
            Kind::Comment
        } else if rest.starts_with("<![CDATA[") {
            self.until(9, "]]>")?;
            if self.open.is_empty() && !self.fragment {
                return fail(start, Fault::Syntax);
            }
            Kind::Cdata
        } else if rest.starts_with("<?") {
            self.at += 2;
            name = self.name()?;
            self.until(0, "?>")?;
            if start > 0 && self.text[name.clone()].eq_ignore_ascii_case("xml") {
                return fail(start, Fault::Declaration);
            }
            Kind::Instruction
        } else if rest.starts_with("<!DOCTYPE") {
            if self.roots > 0 || self.has_doctype {
                return fail(start, Fault::Syntax);
            }
            self.doctype()?;
            self.has_doctype = true;
            Kind::Doctype
        } else {
            return fail(start + 1, Fault::Syntax);
        };
        self.push(kind, start, name, 0..0);
        Ok(())
    }

    fn until(&mut self, skip: usize, end: &str) -> Step<()> {
        let from = self.at + skip;
        match self.text[from..].find(end) {
            Some(found) => {
                self.at = from + found + end.len();
                Ok(())
            }
            None => fail(self.at, Fault::Unfinished),
        }
    }

    fn doctype(&mut self) -> Step<()> {
        let start = self.at;
        let mut depth = 0usize;
        while let Some(c) = self.text[self.at..].chars().next() {
            match c {
                '"' | '\'' => {
                    self.at += 1;
                    self.until(0, if c == '"' { "\"" } else { "'" })?;
                    continue;
                }
                '<' if self.text[self.at..].starts_with("<!--") => {
                    self.until(4, "-->")?;
                    continue;
                }
                '<' if self.peek(1) == b'?' => {
                    self.until(2, "?>")?;
                    continue;
                }
                '<' | '[' => depth += 1,
                ']' => depth = depth.saturating_sub(1),
                '>' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        self.at += 1;
                        return Ok(());
                    }
                }
                _ => {}
            }
            self.at += c.len_utf8();
        }
        fail(start, Fault::Unfinished)
    }

    fn spaces(&mut self) -> bool {
        let mut breaks = false;
        while let Some(byte) = self.bytes.get(self.at)
            && matches!(byte, b' ' | b'\t' | b'\r' | b'\n')
        {
            breaks |= matches!(byte, b'\r' | b'\n');
            self.at += 1;
        }
        breaks
    }

    fn name(&mut self) -> Step<Range<usize>> {
        let start = self.at;
        if !starts_name(self.peek(0)) {
            return self.misplaced();
        }
        while let Some(byte) = self.bytes.get(self.at)
            && in_name(*byte)
        {
            self.at += 1;
        }
        Ok(start..self.at)
    }

    fn tag(&mut self) -> Step<()> {
        let start = self.at;
        if self.open.is_empty() {
            self.roots += 1;
            if self.roots > 1 && !self.fragment {
                return fail(start, Fault::Roots);
            }
        }
        self.at += 1;
        let name = self.name()?;
        let first = self.attributes.len();
        if self.peek(0) != b'>' {
            self.fields(start, first)?;
        }
        let kind = if self.peek(0) == b'/' {
            self.at += 1;
            Kind::Empty
        } else {
            self.open.push(name.clone());
            Kind::Open
        };
        if self.peek(0) != b'>' {
            return self.misplaced();
        }
        self.at += 1;
        self.push(kind, start, name, first..self.attributes.len());
        Ok(())
    }

    fn fields(&mut self, start: usize, first: usize) -> Step<()> {
        let mut seen = HashSet::new();
        loop {
            let gap = self.at;
            let breaks = self.spaces();
            if matches!(self.peek(0), b'>' | b'/') {
                return Ok(());
            }
            if self.at == self.bytes.len() {
                return fail(start, Fault::Unfinished);
            }
            if gap == self.at {
                return self.misplaced();
            }
            let attribute = self.field(breaks)?;
            let name = &self.text[attribute.name.clone()];
            let count = self.attributes.len() - first;
            let repeated = if count < 12 {
                let mut known = self.attributes[first..].iter();
                known.any(|a| a.name.len() == name.len() && self.text[a.name.clone()] == *name)
            } else {
                if seen.is_empty() {
                    seen.extend(
                        self.attributes[first..]
                            .iter()
                            .map(|a| self.text[a.name.clone()].to_owned()),
                    );
                }
                !seen.insert(name.to_owned())
            };
            if repeated {
                return fail(attribute.name.start, Fault::Repeated(name.to_owned()));
            }
            self.attributes.push(attribute);
        }
    }

    fn field(&mut self, breaks: bool) -> Step<Attribute> {
        let name = self.name()?;
        self.spaces();
        if self.peek(0) != b'=' {
            return fail(self.at, Fault::Quotes);
        }
        self.at += 1;
        self.spaces();
        let quote = self.peek(0);
        if !matches!(quote, b'"' | b'\'') {
            return fail(self.at, Fault::Quotes);
        }
        let opening = self.at;
        let rest = &self.text[opening + 1..];
        let Some(length) = rest.find(char::from(quote)) else {
            return fail(opening, Fault::Unfinished);
        };
        let value = opening + 1..opening + 1 + length;
        if let Some(found) = rest[..length].find('<') {
            return fail(value.start + found, Fault::Syntax);
        }
        if rest[..length].contains('&') {
            self.entities(value.clone())?;
        }
        self.at = value.end + 1;
        Ok(Attribute { name, value, breaks })
    }

    #[inline(never)]
    fn entities(&self, range: Range<usize>) -> Step<()> {
        let text = &self.text[range.clone()];
        for (index, _) in text.match_indices('&') {
            let body = &text[index + 1..];
            let end = body
                .bytes()
                .position(|b| !in_name(b) && b != b'#')
                .unwrap_or(body.len());
            let name = &body[..end];
            let declared = self.has_doctype && name.bytes().next().is_some_and(starts_name);
            let known = body[end..].starts_with(';')
                && match name.strip_prefix('#') {
                    Some(number) => character(number).is_some(),
                    None => decode_name(name).is_some() || declared,
                };
            if !known {
                return fail(range.start + index, Fault::Entity);
            }
        }
        Ok(())
    }
}

fn character(number: &str) -> Option<char> {
    let code = match number.strip_prefix('x') {
        Some(hex) => u32::from_str_radix(hex, 16),
        None => number.parse(),
    };
    char::from_u32(code.ok()?)
}

fn decode_name(name: &str) -> Option<char> {
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        _ => return None,
    })
}

pub fn decode(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(start) = rest.find('&') {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let end = rest.find(';');
        let found = end.and_then(|end| {
            let name = &rest[1..end];
            name.strip_prefix('#').map_or_else(|| decode_name(name), character)
        });
        match (found, end) {
            (Some(c), Some(end)) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

pub fn cut(text: &str, length: usize) -> &str {
    let mut end = text.len().min(length);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

pub fn locate(text: &str, offset: usize) -> (usize, usize) {
    let mut start = 0;
    let mut line = 0;
    let bytes = text.as_bytes();
    for index in 0..offset.min(bytes.len()) {
        if bytes[index] == b'\n' || bytes[index] == b'\r' && bytes.get(index + 1) != Some(&b'\n') {
            line += 1;
            start = index + 1;
        }
    }
    let column = text.get(start..offset).map_or(0, |t| t.chars().count());
    (line, column)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fault(text: &str) -> Option<(usize, Fault)> {
        scan(text, false).problem.map(|p| (p.at, p.fault))
    }

    #[test]
    fn accepts_well_formed_documents() {
        let text = "<?xml version=\"1.0\"?>\r\n<!DOCTYPE a [<!ENTITY x \"]>\"> <!-- ]> -->]>\n<a b='1' c=\"&lt;\">\
                    &x;&#xE8;<![CDATA[<&]]><!-- c --><ñ:è/></a>\n";
        assert_eq!(fault(text), None);
    }

    #[test]
    fn reports_where_and_what() {
        assert_eq!(fault(""), Some((0, Fault::Roots)));
        assert_eq!(fault("<a><b></a>").map(|f| f.0), Some(6));
        assert_eq!(fault("<a><b>"), Some((3, Fault::Unclosed("b".into()))));
        assert_eq!(fault("<a/><b/>"), Some((4, Fault::Roots)));
        assert_eq!(fault("<a b=1/>"), Some((5, Fault::Quotes)));
        assert_eq!(fault("<a b='1' b='2'/>"), Some((9, Fault::Repeated("b".into()))));
        assert_eq!(fault("<a>è & c</a>"), Some((6, Fault::Entity)));
        assert_eq!(fault("<a>&x;</a>"), Some((3, Fault::Entity)));
        assert_eq!(fault("<a"), Some((0, Fault::Unfinished)));
        assert_eq!(fault("<!-- a"), Some((0, Fault::Unfinished)));
        assert_eq!(fault(" <?xml version='1.0'?><a/>"), Some((1, Fault::Declaration)));
        assert_eq!(fault("</a>"), Some((0, Fault::UnexpectedClose("a".into()))));
        assert_eq!(fault("<a/> x"), Some((5, Fault::Syntax)));
    }

    #[test]
    fn never_panics_on_truncated_input() {
        let text = "<?xml version=\"1.0\"?><!DOCTYPE a [<!ENTITY x 'è'>]><a b='è'>&amp;<![CDATA[è]]><!--è--></a>";
        for end in (0..text.len()).filter(|end| text.is_char_boundary(*end)) {
            scan(&text[..end], false);
            scan(&text[end..], true);
        }
    }

    #[test]
    fn locates_lines_and_columns() {
        assert_eq!(locate("a\r\nèb\rc", 6), (1, 2));
        assert_eq!(locate("a\r\nèb\rc", 7), (2, 0));
    }
}
