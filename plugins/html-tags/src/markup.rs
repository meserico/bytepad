use std::{collections::HashMap, ops::Range};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    Html,
    Component,
    Strict,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Open,
    Close,
    Empty,
    Other,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Token {
    pub range: Range<usize>,
    pub name: Range<usize>,
    pub kind: Kind,
}

const BRACES: usize = 20_000;
const VOID: [&str; 14] = [
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source", "track", "wbr",
];
const RAW: [&str; 4] = ["script", "style", "textarea", "title"];
const BLOCKS: [&str; 25] = [
    "address",
    "article",
    "aside",
    "blockquote",
    "dd",
    "div",
    "dl",
    "dt",
    "footer",
    "form",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "header",
    "li",
    "main",
    "ol",
    "p",
    "section",
    "table",
    "tr",
    "ul",
];

pub fn mode_of(language: &str) -> Mode {
    match language {
        "xml" | "xslt" | "svg" | "jsx" | "tsx" => Mode::Strict,
        "vue" | "svelte" | "astro" => Mode::Component,
        _ => Mode::Html,
    }
}

impl Mode {
    pub fn key(self, name: &str) -> String {
        if self == Self::Html {
            name.to_ascii_lowercase()
        } else {
            name.to_owned()
        }
    }

    pub fn is_void(self, name: &str) -> bool {
        self != Self::Strict && VOID.contains(&self.key(name).as_str())
    }
}

fn find(text: &str, from: usize, needle: &str) -> Option<usize> {
    text[from..].find(needle).map(|at| from + at + needle.len())
}

fn braces_end(bytes: &[u8], start: usize) -> Option<usize> {
    let mut depth = 0;
    let mut quote = None;
    for (offset, byte) in bytes[start..].iter().take(BRACES).enumerate() {
        match (quote, byte) {
            (Some(open), _) if open == *byte => quote = None,
            (Some(_), b'\n') => quote = None,
            (Some(_), _) => {}
            (None, b'"' | b'\'') => quote = Some(*byte),
            (None, b'{') => depth += 1,
            (None, b'}') => {
                depth -= 1;
                if depth == 0 {
                    return Some(start + offset + 1);
                }
            }
            _ => {}
        }
    }
    None
}

#[derive(Default)]
struct Scanner {
    no_quote: [bool; 2],
}

impl Scanner {
    fn quote_end(&mut self, text: &str, at: usize) -> Option<usize> {
        let (index, quote) = if text.as_bytes()[at] == b'"' {
            (0, "\"")
        } else {
            (1, "'")
        };
        if self.no_quote[index] {
            return None;
        }
        let end = find(text, at + 1, quote);
        self.no_quote[index] = end.is_none();
        end
    }

    fn tag_end(&mut self, text: &str, mut at: usize) -> Option<usize> {
        let bytes = text.as_bytes();
        loop {
            let rest = bytes.get(at..)?;
            at += rest
                .iter()
                .position(|b| matches!(b, b'>' | b'"' | b'\'' | b'{' | b'<'))?;
            at = match bytes[at] {
                b'>' => return Some(at + 1),
                b'"' | b'\'' => self.quote_end(text, at)?,
                b'{' => braces_end(bytes, at).unwrap_or(at + 1),
                b'<' if bytes.get(at + 1) == Some(&b'?') => find(text, at, "?>")?,
                b'<' if bytes.get(at + 1) == Some(&b'%') => find(text, at, "%>")?,
                b'<' => return None,
                _ => at + 1,
            };
        }
    }
}

fn is_name(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b':' | b'.') || byte >= 0x80
}

fn raw_end(text: &str, from: usize, name: &str) -> usize {
    let bytes = text.as_bytes();
    let mut at = from;
    while let Some(offset) = text[at..].find("</") {
        at += offset;
        let end = at + 2 + name.len();
        let same = bytes
            .get(at + 2..end)
            .is_some_and(|found| found.eq_ignore_ascii_case(name.as_bytes()));
        if same && !bytes.get(end).is_some_and(|b| is_name(*b)) {
            return at;
        }
        at += 2;
    }
    text.len()
}

pub fn scan(text: &str, mode: Mode) -> Vec<Token> {
    let bytes = text.as_bytes();
    let mut scanner = Scanner::default();
    let mut tokens = Vec::new();
    let mut at = 0;
    while let Some(offset) = text[at..].find('<') {
        let start = at + offset;
        let rest = &text[start..];
        let skipped = [
            ("<!--", "-->"),
            ("<![CDATA[", "]]>"),
            ("<?", "?>"),
            ("<%", "%>"),
            ("<!", ">"),
        ];
        if let Some((open, close)) = skipped.iter().find(|(open, _)| rest.starts_with(open)) {
            at = find(text, start + open.len(), close).unwrap_or(text.len());
            tokens.push(Token {
                range: start..at,
                name: start..start,
                kind: Kind::Other,
            });
            continue;
        }
        let closing = rest.starts_with("</");
        let from = start + 1 + usize::from(closing);
        let to = from + bytes[from..].iter().take_while(|b| is_name(**b)).count();
        let fragment = mode != Mode::Html && bytes.get(from) == Some(&b'>');
        let named = bytes
            .get(from)
            .is_some_and(|b| b.is_ascii_alphabetic() || matches!(b, b'_' | b':') || *b >= 0x80);
        if !named && !fragment {
            at = start + 1;
            continue;
        }
        let Some(end) = scanner.tag_end(text, to) else {
            at = to;
            continue;
        };
        let name = &text[from..to];
        let kind = match closing {
            true => Kind::Close,
            false if text[to..end].ends_with("/>") || mode.is_void(name) => Kind::Empty,
            false => Kind::Open,
        };
        tokens.push(Token {
            range: start..end,
            name: from..to,
            kind,
        });
        at = end;
        if kind == Kind::Open && mode != Mode::Strict && RAW.contains(&mode.key(name).as_str()) {
            at = raw_end(text, end, name);
        }
    }
    tokens
}

fn walk(text: &str, tokens: &[Token], mode: Mode) -> (Vec<(usize, usize)>, Vec<usize>) {
    let mut open: Vec<(usize, String)> = Vec::new();
    let mut counts: HashMap<String, usize> = HashMap::new();
    let mut pairs = Vec::new();
    for (index, token) in tokens.iter().enumerate() {
        let key = || mode.key(&text[token.name.clone()]);
        match token.kind {
            Kind::Open => {
                *counts.entry(key()).or_default() += 1;
                open.push((index, key()));
            }
            Kind::Close if counts.get(&key()).is_some_and(|count| *count > 0) => {
                while let Some((start, name)) = open.pop() {
                    if let Some(count) = counts.get_mut(&name) {
                        *count -= 1;
                    }
                    if name == key() {
                        pairs.push((start, index));
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    (pairs, open.into_iter().map(|(index, _)| index).collect())
}

pub struct Pair {
    pub open: Token,
    pub close: Token,
}

impl Pair {
    pub fn outer(&self) -> Range<usize> {
        self.open.range.start..self.close.range.end
    }

    pub fn inner(&self) -> Range<usize> {
        self.open.range.end..self.close.range.start
    }
}

pub fn enclosing(text: &str, mode: Mode, selection: &Range<usize>, inner: bool) -> Option<Pair> {
    let tokens = scan(text, mode);
    let (pairs, _) = walk(text, &tokens, mode);
    let pairs = pairs.into_iter().map(|(open, close)| Pair {
        open: tokens[open].clone(),
        close: tokens[close].clone(),
    });
    let fits = |pair: &Pair| {
        let outer = pair.outer();
        let taken = if inner { pair.inner() } else { outer.clone() };
        let done = !selection.is_empty() && (taken == *selection || inner && outer == *selection);
        outer.start <= selection.start && selection.end <= outer.end && !done
    };
    pairs.filter(fits).max_by_key(|pair| pair.open.range.start)
}

pub fn unclosed(text: &str, mode: Mode) -> Option<String> {
    let tokens = scan(text, mode);
    let (_, open) = walk(text, &tokens, mode);
    open.last().map(|index| text[tokens[*index].name.clone()].to_owned())
}

fn attributes(text: &str, from: usize, to: usize) -> Option<Vec<Range<usize>>> {
    let bytes = text.as_bytes();
    let blank = |at: usize| at < to && bytes[at].is_ascii_whitespace();
    let mut found = Vec::new();
    let mut at = from;
    loop {
        while blank(at) || at < to && bytes[at] == b'/' {
            at += 1;
        }
        if at >= to {
            return Some(found);
        }
        if matches!(bytes[at], b'{' | b'<') {
            return None;
        }
        let start = at;
        while at < to && !bytes[at].is_ascii_whitespace() && !matches!(bytes[at], b'=' | b'/') || at == start {
            at += 1;
        }
        let mut end = at;
        while blank(at) {
            at += 1;
        }
        if at < to && bytes[at] == b'=' {
            at += 1;
            while blank(at) {
                at += 1;
            }
            match bytes.get(at).filter(|_| at < to) {
                Some(b'"') => at = find(text, at + 1, "\"")?,
                Some(b'\'') => at = find(text, at + 1, "'")?,
                Some(b'{') => at = braces_end(bytes, at)?,
                _ => {
                    while at < to && !bytes[at].is_ascii_whitespace() {
                        at += 1;
                    }
                }
            }
            end = at;
        }
        if end > to {
            return None;
        }
        found.push(start..end);
    }
}

pub fn sort_attributes(text: &str, mode: Mode) -> String {
    let mut out = String::with_capacity(text.len());
    let mut done = 0;
    for token in scan(text, mode)
        .iter()
        .filter(|t| matches!(t.kind, Kind::Open | Kind::Empty))
    {
        let inside = text[..token.range.end - 1]
            .trim_end_matches('/')
            .len()
            .max(token.name.end);
        let Some(slots) = attributes(text, token.name.end, inside) else {
            continue;
        };
        let mut sorted: Vec<&str> = slots.iter().map(|slot| &text[slot.clone()]).collect();
        sorted.sort_by_cached_key(|text| text.split(['=', ' ', '\n']).next().unwrap_or("").to_lowercase());
        for (slot, attribute) in slots.iter().zip(sorted) {
            out.push_str(&text[done..slot.start]);
            out.push_str(attribute);
            done = slot.end;
        }
    }
    out + &text[done..]
}

pub fn strip(text: &str, mode: Mode) -> String {
    let mut out = String::new();
    let mut at = 0;
    let mut hidden = false;
    for token in scan(text, mode) {
        let content = &text[at..token.range.start];
        if token.range.start >= at && !hidden {
            decode(content, &mut out);
        }
        at = token.range.end;
        if text[token.range.clone()].starts_with("<![CDATA[") {
            let end = if text[..at].ends_with("]]>") { at - 3 } else { at };
            out.push_str(&text[(token.range.start + 9).min(end)..end]);
        }
        if mode == Mode::Strict {
            continue;
        }
        let name = text[token.name.clone()].to_ascii_lowercase();
        hidden = token.kind == Kind::Open && matches!(name.as_str(), "script" | "style");
        let breaks = name == "br" || token.kind == Kind::Close && BLOCKS.contains(&name.as_str());
        let next = text[at..].trim_start_matches([' ', '\t']);
        if breaks && !next.is_empty() && !next.starts_with(['\n', '\r']) && (name == "br" || !out.ends_with('\n')) {
            out.push('\n');
        } else if token.kind == Kind::Close
            && matches!(name.as_str(), "td" | "th")
            && !out.ends_with(char::is_whitespace)
        {
            out.push(' ');
        }
    }
    if !hidden {
        decode(&text[at..], &mut out);
    }
    out
}

const ENTITIES: &str = "amp & lt < gt > quot \" apos ' copy © reg ® trade ™ euro € pound £ yen ¥ cent ¢ sect § para ¶ \
    deg ° plusmn ± micro µ middot · bull • hellip … ndash – mdash — lsquo ‘ rsquo ’ ldquo “ rdquo ” sbquo ‚ bdquo „ \
    laquo « raquo » lsaquo ‹ rsaquo › times × divide ÷ frac12 ½ frac14 ¼ frac34 ¾ sup1 ¹ sup2 ² sup3 ³ iexcl ¡ \
    iquest ¿ ordf ª ordm º not ¬ macr ¯ acute ´ cedil ¸ uml ¨ curren ¤ brvbar ¦ agrave à aacute á acirc â atilde ã \
    auml ä aring å aelig æ ccedil ç egrave è eacute é ecirc ê euml ë igrave ì iacute í icirc î iuml ï eth ð ntilde ñ \
    ograve ò oacute ó ocirc ô otilde õ ouml ö oslash ø ugrave ù uacute ú ucirc û uuml ü yacute ý thorn þ yuml ÿ \
    szlig ß Agrave À Aacute Á Acirc Â Atilde Ã Auml Ä Aring Å AElig Æ Ccedil Ç Egrave È Eacute É Ecirc Ê Euml Ë \
    Igrave Ì Iacute Í Icirc Î Iuml Ï ETH Ð Ntilde Ñ Ograve Ò Oacute Ó Ocirc Ô Otilde Õ Ouml Ö Oslash Ø Ugrave Ù \
    Uacute Ú Ucirc Û Uuml Ü Yacute Ý THORN Þ oelig œ OElig Œ scaron š Scaron Š larr ← uarr ↑ rarr → darr ↓ harr ↔ \
    minus − ne ≠ le ≤ ge ≥ infin ∞ asymp ≈ radic √ sum ∑ part ∂ int ∫ pi π alpha α beta β gamma γ delta δ lambda λ \
    mu μ omega ω Omega Ω sigma σ dagger † Dagger ‡ permil ‰ prime ′ Prime ″ check ✓";

fn entity(name: &str) -> Option<char> {
    if let Some(number) = name.strip_prefix('#') {
        let code = match number.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
            None => number.parse().ok()?,
        };
        return char::from_u32(code)
            .filter(|c| *c != '\0')
            .map(|c| if c == '\u{a0}' { ' ' } else { c });
    }
    if matches!(name, "nbsp" | "ensp" | "emsp" | "thinsp") {
        return Some(' ');
    }
    let mut words = ENTITIES.split_whitespace();
    while let (Some(known), Some(text)) = (words.next(), words.next()) {
        if known == name {
            return text.chars().next();
        }
    }
    None
}

fn decode(text: &str, out: &mut String) {
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at + 1..];
        let length = rest
            .bytes()
            .take(12)
            .take_while(|b| b.is_ascii_alphanumeric() || *b == b'#')
            .count();
        match entity(&rest[..length]).filter(|_| rest[length..].starts_with(';')) {
            Some(c) => {
                out.push(c);
                rest = &rest[length + 1..];
            }
            None => out.push('&'),
        }
    }
    out.push_str(rest);
}

pub fn split_tag(input: &str) -> Option<(&str, &str)> {
    let inside = input
        .trim()
        .trim_start_matches('<')
        .trim_end_matches('>')
        .trim_end_matches('/')
        .trim();
    let (name, _) = inside.split_once(char::is_whitespace).unwrap_or((inside, ""));
    is_valid_name(name).then_some((name, inside))
}

pub fn is_valid_name(name: &str) -> bool {
    let start = name
        .bytes()
        .next()
        .is_some_and(|b| b.is_ascii_alphabetic() || b == b'_' || b >= 0x80);
    start && name.bytes().all(is_name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn around(text: &str, mode: Mode, at: usize) -> Option<&str> {
        enclosing(text, mode, &(at..at), false).map(|pair| &text[pair.outer()])
    }

    #[test]
    fn pairs_ignore_what_is_not_a_tag() {
        let html = "<div a=\"x>y\"><!-- <p> --><br><script>if (a</b/.x) '</div>'</script><P>é<li>one</p></div>";
        let at = html.find('é').unwrap();
        assert_eq!(around(html, Mode::Html, at), Some("<P>é<li>one</p>"));
        assert_eq!(around(html, Mode::Html, 14), Some(html));
        assert_eq!(
            around(html, Mode::Html, html.find("if").unwrap()),
            Some("<script>if (a</b/.x) '</div>'</script>")
        );
        assert_eq!(around("<P>x</p>", Mode::Strict, 3), None);
        assert_eq!(around("a < b && c > d", Mode::Html, 5), None);
        assert_eq!(
            around("<A f={() => x > \"}\"}>{b}</A>", Mode::Strict, 23),
            Some("<A f={() => x > \"}\"}>{b}</A>")
        );
    }

    #[test]
    fn selection_grows_to_the_parent() {
        let text = "<a><b>x</b></a>";
        assert_eq!(enclosing(text, Mode::Html, &(3..11), false).unwrap().outer(), 0..15);
        assert_eq!(enclosing(text, Mode::Html, &(6..6), true).unwrap().inner(), 6..7);
        assert_eq!(enclosing(text, Mode::Html, &(6..7), true).unwrap().inner(), 3..11);
    }

    #[test]
    fn finds_the_open_tag() {
        assert_eq!(unclosed("<ul><li>a</li><img><b", Mode::Html), Some("ul".into()));
        assert_eq!(unclosed("<p><img>", Mode::Strict), Some("img".into()));
        assert_eq!(unclosed("<p></p>", Mode::Html), None);
    }

    #[test]
    fn sorts_attributes_in_place() {
        assert_eq!(
            sort_attributes("<a id=x\n  Class=\"b c\" disabled/>é<b z y='1'>", Mode::Html),
            "<a Class=\"b c\"\n  disabled id=x/>é<b y='1' z>"
        );
        assert_eq!(sort_attributes("<a b {...c} a>", Mode::Strict), "<a b {...c} a>");
        assert_eq!(sort_attributes("<a href=/x/y/ b>", Mode::Html), "<a b href=/x/y/>");
    }

    #[test]
    fn strips_to_text() {
        let html = "<!doctype html><style>p{}</style><h1>T&eacute;</h1><p>a &amp;lt; b&nbsp;&unknown; &#x41;<br>c</p>\n<td>1</td><td>2</td>";
        assert_eq!(strip(html, Mode::Html), "Té\na &lt; b &unknown; A\nc\n1 2 ");
        assert_eq!(strip("<a>1 < 2 <![CDATA[<x>]]></a>", Mode::Strict), "1 < 2 <x>");
    }

    #[test]
    fn odd_input_never_panics() {
        for text in [
            "",
            "<",
            "</",
            "<é",
            "<a",
            "<a \"",
            "<a '\"<b",
            "<!--",
            "<![CDATA[",
            "<![CDATA[]]",
            "<a =>",
            "<a b= >",
            "<a/ >",
            "&",
            "&#xffffffff;",
            "&#é;",
            "<a b=\"'>",
            "<>x</>",
        ] {
            for mode in [Mode::Html, Mode::Component, Mode::Strict] {
                strip(text, mode);
                sort_attributes(text, mode);
                unclosed(text, mode);
                around(text, mode, 0);
            }
        }
        assert_eq!(split_tag("<div class='a'>"), Some(("div", "div class='a'")));
        assert_eq!(split_tag("1x"), None);
        assert_eq!(split_tag(""), None);
    }
}
