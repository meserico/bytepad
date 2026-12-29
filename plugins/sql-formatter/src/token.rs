use crate::words::{Set, find, is_keyword, word};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Word,
    Quoted,
    Text,
    Number,
    Operator,
    Open,
    Close,
    Comma,
    Semicolon,
    Dot,
    LineComment,
    BlockComment,
    Raw,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Token<'a> {
    pub kind: Kind,
    pub text: &'a str,
    pub at: usize,
    pub breaks: usize,
    pub spaced: bool,
    pub word: u8,
}

impl Token<'_> {
    pub fn end(&self) -> usize {
        self.at + self.text.len()
    }

    #[inline(always)]
    pub fn is(&self, word: u8) -> bool {
        self.word == word
    }

    pub fn is_any(&self, words: Set) -> bool {
        words.has(self.word)
    }

    pub fn is_keyword(&self) -> bool {
        is_keyword(self.word)
    }

    pub fn is_comment(&self) -> bool {
        matches!(self.kind, Kind::LineComment | Kind::BlockComment)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Dialect {
    pub hash_comments: bool,
    pub backslashes: bool,
    pub brackets: bool,
}

impl Dialect {
    pub fn of(language: &str) -> Self {
        Self {
            hash_comments: language == "mysql",
            backslashes: language == "mysql",
            brackets: matches!(language, "tsql" | "sqlite"),
        }
    }
}

struct Lexer<'a> {
    text: &'a str,
    bytes: &'a [u8],
    at: usize,
    dialect: Dialect,
}

#[inline(always)]
pub fn is_word(byte: u8) -> bool {
    WORD_BYTES[usize::from(byte)]
}

pub fn tokenize(text: &str, dialect: Dialect) -> Result<Vec<Token<'_>>, usize> {
    let mut lexer = Lexer {
        text,
        bytes: text.as_bytes(),
        at: 0,
        dialect,
    };
    let mut tokens: Vec<Token> = Vec::with_capacity(text.len() / 3 + 8);
    let mut previous = 0;
    loop {
        let breaks = lexer.blank();
        let at = lexer.at;
        let Some(first) = lexer.bytes.get(at) else {
            return Ok(tokens);
        };
        let spaced = at > previous || at == 0;
        let kind = match PLAIN[usize::from(first & 127)] {
            Some(Kind::Word) if *first < 128 => {
                lexer.word();
                Kind::Word
            }
            Some(Kind::Number) if *first < 128 => {
                lexer.number();
                Kind::Number
            }
            Some(Kind::Operator) if *first < 128 => {
                lexer.operator();
                Kind::Operator
            }
            Some(kind) if *first < 128 => {
                lexer.at += 1;
                kind
            }
            _ => lexer.next(if spaced { None } else { tokens.last() }, breaks > 0 || at == 0)?,
        };
        let text = &text[at..lexer.at];
        tokens.push(Token {
            kind,
            text,
            at,
            breaks,
            spaced,
            word: if kind == Kind::Word { find(text) } else { 0 },
        });
        previous = lexer.at;
    }
}

const PLAIN: [Option<Kind>; 128] = {
    let mut plain = [None; 128];
    let mut byte = b'A';
    while byte <= b'z' {
        if byte.is_ascii_alphabetic() && !matches!(byte, b'q' | b'Q') {
            plain[byte as usize] = Some(Kind::Word);
        }
        byte += 1;
    }
    let mut digit = b'0';
    while digit <= b'9' {
        plain[digit as usize] = Some(Kind::Number);
        digit += 1;
    }
    let operators = b"=<>+*|!";
    let mut index = 0;
    while index < operators.len() {
        plain[operators[index] as usize] = Some(Kind::Operator);
        index += 1;
    }
    plain[b'_' as usize] = Some(Kind::Word);
    plain[b'(' as usize] = Some(Kind::Open);
    plain[b')' as usize] = Some(Kind::Close);
    plain[b',' as usize] = Some(Kind::Comma);
    plain[b';' as usize] = Some(Kind::Semicolon);
    plain
};

pub const WORD_BYTES: [bool; 256] = {
    let mut words = [false; 256];
    let mut byte = 0;
    while byte < 256 {
        let c = byte as u8;
        words[byte] = c.is_ascii_alphanumeric() || matches!(c, b'_' | b'$') || c >= 0x80;
        byte += 1;
    }
    words
};

impl Lexer<'_> {
    fn blank(&mut self) -> usize {
        let mut breaks = 0;
        while let Some(byte) = self.bytes.get(self.at) {
            if *byte == b' ' {
                self.at += 1;
            } else if *byte > b' ' && *byte < 0x80 || !self.rare_blank(&mut breaks) {
                break;
            }
        }
        breaks
    }

    #[inline(never)]
    fn rare_blank(&mut self, breaks: &mut usize) -> bool {
        let Some(c) = self.rest().chars().next().filter(|c| c.is_whitespace()) else {
            return false;
        };
        *breaks += usize::from(c == '\n' || c == '\r' && self.peek(1) != b'\n');
        self.at += c.len_utf8();
        true
    }

    fn peek(&self, ahead: usize) -> u8 {
        self.bytes.get(self.at + ahead).copied().unwrap_or(0)
    }

    fn rest(&self) -> &str {
        &self.text[self.at..]
    }

    fn line_end(&self) -> usize {
        self.rest()
            .find(['\n', '\r'])
            .map_or(self.text.len(), |at| self.at + at)
    }

    fn through(&mut self, skip: usize, end: &str) -> Result<(), usize> {
        let from = self.at + skip;
        let found = self.text.get(from..).and_then(|rest| rest.find(end)).ok_or(self.at)?;
        self.at = from + found + end.len();
        Ok(())
    }

    fn quoted(&mut self, quote: u8, backslashes: bool) -> Result<(), usize> {
        let start = self.at;
        self.at += 1;
        loop {
            match self.bytes.get(self.at) {
                None => return Err(start),
                Some(b'\\') if backslashes => self.at = (self.at + 2).min(self.bytes.len()),
                Some(c) if *c == quote && self.peek(1) == quote => self.at += 2,
                Some(c) => {
                    self.at += 1;
                    if *c == quote {
                        return Ok(());
                    }
                }
            }
        }
    }

    fn block_comment(&mut self) -> Result<(), usize> {
        let start = self.at;
        let end = 2 + self.rest()[2..].find("*/").ok_or(start)?;
        let nested = self.rest()[2..end].matches("/*").count();
        self.at += end + 2;
        for _ in 0..nested {
            match self.rest().find("*/") {
                Some(end) if !self.rest()[..end].contains(';') => self.at += end + 2,
                _ => break,
            }
        }
        Ok(())
    }

    fn dollar_quote(&self) -> Option<usize> {
        let rest = &self.rest()[1..];
        let end = rest.find('$')?;
        let tag = &rest[..end];
        let valid = tag.bytes().all(|b| is_word(b) && b != b'$') && !tag.starts_with(|c: char| c.is_ascii_digit());
        valid.then_some(end + 2)
    }

    fn word(&mut self) {
        while let Some(byte) = self.bytes.get(self.at)
            && is_word(*byte)
        {
            self.at += 1;
        }
    }

    #[inline(never)]
    fn next(&mut self, glued: Option<&Token>, line_start: bool) -> Result<Kind, usize> {
        let (first, second) = (self.peek(0), self.peek(1));
        let hash_comment = self.dialect.hash_comments || line_start && matches!(second, b' ' | b'!' | b'#');
        Ok(match first {
            b'-' if second == b'-' => {
                self.at = self.line_end();
                Kind::LineComment
            }
            b'#' if hash_comment => {
                self.at = self.line_end();
                Kind::LineComment
            }
            b'/' if second == b'*' => {
                self.block_comment()?;
                Kind::BlockComment
            }
            b'/' if line_start && self.text[self.at + 1..self.line_end()].trim().is_empty() => {
                self.at += 1;
                Kind::Raw
            }
            b'\'' => {
                let escaped = glued.is_some_and(|t| t.is(word!("e")));
                self.quoted(b'\'', self.dialect.backslashes || escaped)?;
                Kind::Text
            }
            b'"' => {
                self.quoted(b'"', self.dialect.backslashes)?;
                Kind::Quoted
            }
            b'`' => {
                self.quoted(b'`', false)?;
                Kind::Quoted
            }
            b'[' => {
                let index = !self.dialect.brackets
                    && glued.is_some_and(|t| is_name(t) && !t.is_keyword() || t.kind == Kind::Close || t.text == "]");
                if index {
                    self.at += 1;
                    return Ok(Kind::Operator);
                }
                match self.through(1, "]") {
                    Ok(()) => {
                        while self.dialect.brackets && self.peek(0) == b']' {
                            self.through(1, "]")?;
                        }
                    }
                    Err(_) => self.at += 1,
                }
                Kind::Quoted
            }
            b'{' if matches!(second, b'{' | b'%' | b'#') => {
                let end = [("{{", "}}"), ("{%", "%}"), ("{#", "#}")];
                let end = end
                    .iter()
                    .find(|(open, _)| self.rest().starts_with(open))
                    .map_or("}", |(_, end)| *end);
                self.through(2, end)?;
                Kind::Quoted
            }
            b'$' if second == b'{' => {
                self.through(2, "}")?;
                Kind::Quoted
            }
            b'$' => match self.dollar_quote() {
                Some(length) => {
                    let tag = self.rest()[..length].to_owned();
                    self.through(length, &tag)?;
                    Kind::Text
                }
                None => {
                    self.at += 1;
                    self.word();
                    Kind::Word
                }
            },
            b'q' | b'Q' if second == b'\'' && self.at + 2 < self.bytes.len() => {
                let open = self.text[self.at + 2..].chars().next().unwrap_or('\'');
                let close = match open {
                    '[' => ']',
                    '(' => ')',
                    '{' => '}',
                    '<' => '>',
                    other => other,
                };
                self.through(2 + open.len_utf8(), &format!("{close}'"))?;
                Kind::Text
            }
            b'0'..=b'9' | b'.' if first != b'.' || second.is_ascii_digit() && glued.is_none_or(|t| !is_name(t)) => {
                self.number();
                Kind::Number
            }
            b'@' | b':' | b'#' if is_word(second) || first == b'@' && second == b'@' => {
                self.at += if second == b'@' { 2 } else { 1 };
                self.word();
                Kind::Word
            }
            b'%' if second == b'('
                && self
                    .rest()
                    .find(')')
                    .is_some_and(|end| end < 60 && self.peek(end + 1) == b's') =>
            {
                self.through(1, ")s")?;
                Kind::Word
            }
            b'%' if second == b's' && glued.is_none() && !is_word(self.peek(2)) => {
                self.at += 2;
                Kind::Word
            }
            b'(' | b')' | b',' | b';' | b'.' => {
                self.at += 1;
                match first {
                    b'(' => Kind::Open,
                    b')' => Kind::Close,
                    b',' => Kind::Comma,
                    b';' => Kind::Semicolon,
                    _ => Kind::Dot,
                }
            }
            b if is_word(b) => {
                self.word();
                Kind::Word
            }
            _ => {
                self.operator();
                Kind::Operator
            }
        })
    }

    fn number(&mut self) {
        let hex = self.peek(0) == b'0' && matches!(self.peek(1), b'x' | b'X');
        loop {
            let byte = self.peek(0);
            let exponent = !hex && matches!(byte, b'e' | b'E');
            if exponent && matches!(self.peek(1), b'+' | b'-') && self.peek(2).is_ascii_digit() {
                self.at += 2;
            } else if is_word(byte) || byte == b'.' && self.peek(1) != b'.' {
                self.at += 1;
            } else {
                break;
            }
        }
    }

    fn operator(&mut self) {
        let start = self.at;
        while let Some(byte) = self.bytes.get(self.at) {
            let next = self.peek(1);
            let comment = *byte == b'-' && next == b'-' || *byte == b'/' && next == b'*';
            let sign = self.at > start && matches!(byte, b'-' | b'+') && self.bytes[start] != b'-';
            let sign = sign && !matches!(self.bytes[self.at - 1], b'@' | b'~' | b'<' | b'|' | b'#' | b'&');
            let part = matches!(
                byte,
                b'=' | b'<' | b'>' | b'!' | b'+' | b'-' | b'*' | b'/' | b'%' | b'|'
            ) || matches!(byte, b'&' | b'^' | b'~' | b'#' | b'@' | b':' | b'?');
            let parameter = self.at > start && matches!(byte, b':' | b'@' | b'?') && *byte != self.bytes[self.at - 1];
            let parameter = parameter && (is_word(next) || *byte == b'?');
            if !part || comment || sign || parameter {
                break;
            }
            self.at += 1;
        }
        if self.at == start {
            self.at += self.rest().chars().next().map_or(1, char::len_utf8);
        }
    }
}

pub fn is_name(token: &Token) -> bool {
    matches!(token.kind, Kind::Word | Kind::Quoted)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn split(text: &str, language: &str) -> Vec<String> {
        let tokens = tokenize(text, Dialect::of(language)).unwrap();
        tokens.iter().map(|t| t.text.to_owned()).collect()
    }

    #[test]
    fn splits_common_syntax() {
        assert_eq!(
            split("a.b>=-1.5e-3--c\n||'x''y'", "sql"),
            ["a", ".", "b", ">=", "-", "1.5e-3", "--c", "||", "'x''y'"]
        );
        assert_eq!(
            split("x::int = :id AND @v<>$1", "sql"),
            ["x", "::", "int", "=", ":id", "AND", "@v", "<>", "$1"]
        );
        assert_eq!(
            split("a->>'b' @> c[1]", "postgresql"),
            ["a", "->>", "'b'", "@>", "c", "[", "1", "]"]
        );
        assert_eq!(split("[a b].[c]]d]", "tsql"), ["[a b]", ".", "[c]]d]"]);
        assert_eq!(split("$f$ it's; $f$ q'[it's]'", "sql"), ["$f$ it's; $f$", "q'[it's]'"]);
        assert_eq!(split("'a\\'b' # c", "mysql"), ["'a\\'b'", "# c"]);
        assert_eq!(split("'a\\' b", "sql"), ["'a\\'", "b"]);
        assert_eq!(split("{{ ref('x') }} %(id)s", "sql"), ["{{ ref('x') }}", "%(id)s"]);
        assert_eq!(split("è=?", "sql"), ["è", "=", "?"]);
    }

    #[test]
    fn reports_unfinished_text() {
        assert_eq!(tokenize("a 'b", Dialect::default()), Err(2));
        assert_eq!(tokenize("a /* b", Dialect::default()), Err(2));
        for text in ["$", "{{", "$$", "q'", "[", "\\", "`", "%(", "@", ":", "#", "."] {
            let _ = tokenize(text, Dialect::default());
        }
    }
}
