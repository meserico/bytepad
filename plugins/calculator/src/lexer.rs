use crate::number::{Fault, Number};

#[derive(Clone, Debug, PartialEq)]
pub enum Token {
    Value(Number),
    Name(String),
    Symbol(&'static str),
    Open,
    Close,
    Separator,
}

const SYMBOLS: [(&str, &str); 19] = [
    ("**", "^"),
    ("<<", "<<"),
    (">>", ">>"),
    ("+", "+"),
    ("-", "-"),
    ("−", "-"),
    ("–", "-"),
    ("*", "*"),
    ("×", "*"),
    ("·", "*"),
    ("/", "/"),
    ("÷", "/"),
    ("^", "^"),
    ("%", "%"),
    ("!", "!"),
    ("&", "&"),
    ("|", "|"),
    ("~", "~"),
    ("√", "√"),
];

fn grouped(text: &str, separator: char) -> bool {
    let mut parts = text.split(separator);
    let first = parts.next().unwrap_or_default();
    (1..=3).contains(&first.len()) && !(first.starts_with('0')) && parts.all(|part| part.len() == 3)
}

fn evidence(run: &str) -> Option<bool> {
    let (dot, comma) = (run.rfind('.'), run.rfind(','));
    match (dot, comma) {
        (Some(dot), Some(comma)) => Some(comma > dot),
        (Some(_), None) if run.matches('.').count() > 1 => Some(true),
        (None, Some(_)) if run.matches(',').count() > 1 => Some(false),
        (Some(_), None) => (!grouped(run, '.')).then_some(false),
        (None, Some(_)) => (!grouped(run, ',')).then_some(true),
        (None, None) => None,
    }
}

fn plain(run: &str, comma: Option<bool>) -> Option<String> {
    let own = evidence(run);
    let comma = own.or(comma).unwrap_or(false);
    let (decimal, group) = if comma { (',', '.') } else { ('.', ',') };
    let (whole, part) = run.split_once(decimal).unwrap_or((run, ""));
    if part.contains(['.', ',']) || (whole.contains(group) && !grouped(whole, group)) {
        return None;
    }
    let whole = whole.replace(group, "");
    Some(if part.is_empty() {
        whole
    } else {
        format!("{whole}.{part}")
    })
}

struct Scanner<'a> {
    text: &'a str,
    comma: Option<bool>,
    groups: Vec<bool>,
}

impl<'a> Scanner<'a> {
    fn run(&self) -> &'a str {
        let list = self.groups.last() == Some(&true);
        let fits = |c: char| c.is_ascii_digit() || c == '.' || c == '_' || (c == ',' && !list);
        let end = self.text.find(|c| !fits(c)).unwrap_or(self.text.len());
        self.text[..end].trim_end_matches([',', '_'])
    }

    fn take(&mut self, length: usize) {
        self.text = &self.text[length..];
    }

    fn based(&mut self) -> Option<Result<Token, Fault>> {
        let radix = match self.text.as_bytes().get(..2)? {
            b"0x" | b"0X" => 16,
            b"0b" | b"0B" => 2,
            b"0o" | b"0O" => 8,
            _ => return None,
        };
        let body = &self.text[2..];
        let end = body
            .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .unwrap_or(body.len());
        let value = i128::from_str_radix(&body[..end].replace('_', ""), radix).map_err(|_| Fault::Syntax);
        self.take(end + 2);
        Some(value.map(|value| Token::Value(Number::Whole(value))))
    }

    fn number(&mut self) -> Result<Token, Fault> {
        if let Some(token) = self.based() {
            return token;
        }
        let run = self.run();
        let mut text = plain(&run.replace('_', ""), self.comma).ok_or(Fault::Syntax)?;
        self.take(run.len());
        let exponent = self.text.strip_prefix(['e', 'E']).map(|rest| {
            let digits = rest.strip_prefix(['+', '-']).unwrap_or(rest);
            let count = digits.bytes().take_while(u8::is_ascii_digit).count();
            (count, rest.len() - digits.len() + count)
        });
        if let Some((1.., length)) = exponent {
            text.push_str(&self.text[..length + 1]);
            self.take(length + 1);
        }
        let value = match text.parse::<i128>() {
            Ok(value) => Number::Whole(value),
            Err(_) => Number::from_real(text.parse().map_err(|_| Fault::Syntax)?)?,
        };
        Ok(Token::Value(value))
    }

    fn opens_list(&self) -> bool {
        let mut depth = 0;
        for c in self.text.chars() {
            depth += i32::from(c == '(') - i32::from(c == ')');
            match c {
                ')' if depth == 0 => break,
                ';' if depth == 1 => return false,
                _ => {}
            }
        }
        true
    }
}

pub fn uses_comma(text: &str) -> Option<bool> {
    let mut found = [false; 2];
    let mut rest = text;
    while let Some(at) = rest.find(|c: char| c.is_ascii_digit()) {
        rest = &rest[at..];
        let end = rest
            .find(|c: char| !c.is_ascii_digit() && !".,".contains(c))
            .unwrap_or(rest.len());
        if let Some(comma) = evidence(rest[..end].trim_end_matches(',')) {
            found[usize::from(comma)] = true;
        }
        rest = &rest[end..];
    }
    match found {
        [false, true] => Some(true),
        [true, false] => Some(false),
        _ => None,
    }
}

pub fn tokens(text: &str, is_function: &dyn Fn(&str) -> bool) -> Result<(Vec<Token>, bool), Fault> {
    let lists = text.contains('(') && !text.contains(';');
    let comma = uses_comma(text).filter(|comma| !(*comma && lists));
    let mut scanner = Scanner {
        text,
        comma,
        groups: Vec::new(),
    };
    let mut found: Vec<Token> = Vec::new();
    let mut nested = 0;
    loop {
        scanner.text = scanner.text.trim_start();
        let Some(c) = scanner.text.chars().next() else { break };
        let next = scanner.text[c.len_utf8()..].chars().next();
        if c.is_ascii_digit() || (c == '.' && next.is_some_and(|c| c.is_ascii_digit())) {
            found.push(scanner.number()?);
        } else if c.is_alphabetic() || c == '_' {
            let end = scanner
                .text
                .find(|c: char| !c.is_alphanumeric() && c != '_')
                .unwrap_or(scanner.text.len());
            found.push(Token::Name(scanner.text[..end].to_owned()));
            scanner.take(end);
        } else if matches!(c, '(' | '[') {
            let call = matches!(found.last(), Some(Token::Name(name)) if is_function(name));
            nested += 1;
            if nested > 100 {
                return Err(Fault::Syntax);
            }
            scanner.groups.push(call && scanner.opens_list());
            found.push(Token::Open);
            scanner.take(1);
        } else if matches!(c, ')' | ']') {
            scanner.groups.pop();
            found.push(Token::Close);
            scanner.take(1);
        } else if c == ';' || c == ',' {
            found.push(Token::Separator);
            scanner.take(1);
        } else {
            let known = SYMBOLS.iter().find(|(mark, _)| scanner.text.starts_with(mark));
            let (mark, symbol) = known.ok_or(Fault::Syntax)?;
            found.push(Token::Symbol(symbol));
            scanner.take(mark.len());
        }
    }
    Ok((found, comma == Some(true)))
}
