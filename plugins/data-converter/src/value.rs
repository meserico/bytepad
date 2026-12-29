use std::collections::HashSet;

pub const MAX_DEPTH: usize = 128;
pub const MAX_NODES: usize = 300_000;

#[derive(Clone, PartialEq, Debug)]
pub enum Value {
    Null,
    Bool(bool),
    Number(String),
    Special(f64),
    Text(String),
    Date(String),
    List(Vec<Value>),
    Table(Vec<(String, Value)>),
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Fault {
    Invalid,
    Repeated(String),
    Complex,
    Key,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Problem {
    pub at: usize,
    pub fault: Fault,
}

pub fn fail<T>(at: usize, fault: Fault) -> Result<T, Problem> {
    Err(Problem { at, fault })
}

fn split_number(text: &str) -> Option<(&str, &str, &str, &str)> {
    let (sign, body) = match text.as_bytes().first()? {
        b'-' => ("-", &text[1..]),
        b'+' => ("", &text[1..]),
        _ => ("", text),
    };
    let digits = |text: &str| text.len() - text.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let (whole, rest) = body.split_at(digits(body));
    let (fraction, rest) = match rest.strip_prefix('.') {
        Some(rest) => rest.split_at(digits(rest)),
        None => ("", rest),
    };
    let exponent = match rest.strip_prefix(['e', 'E']) {
        Some(exponent) => {
            let body = exponent.strip_prefix(['+', '-']).unwrap_or(exponent);
            if body.is_empty() || digits(body) != body.len() {
                return None;
            }
            exponent
        }
        None if rest.is_empty() => "",
        None => return None,
    };
    (!whole.is_empty() || !fraction.is_empty()).then_some((sign, whole, fraction, exponent))
}

pub fn decimal(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    if !matches!(bytes.first()?, b'0'..=b'9' | b'-' | b'+' | b'.') {
        return None;
    }
    if matches!(bytes[0], b'1'..=b'9') && bytes.iter().all(u8::is_ascii_digit) {
        return Some(text.to_owned());
    }
    signed(text)
}

#[inline(never)]
fn signed(text: &str) -> Option<String> {
    let (sign, whole, fraction, exponent) = split_number(text)?;
    if whole.len() > 1 && whole.starts_with('0') {
        return None;
    }
    let mut out = format!("{sign}{}", if whole.is_empty() { "0" } else { whole });
    if text.contains('.') {
        out.push('.');
        out.push_str(if fraction.is_empty() { "0" } else { fraction });
    }
    if !exponent.is_empty() {
        out.push('e');
        out.push_str(exponent);
    }
    Some(out)
}

pub fn radix(text: &str) -> Option<String> {
    let (sign, body) = match text.strip_prefix('-') {
        Some(body) => ("-", body),
        None => ("", text.strip_prefix('+').unwrap_or(text)),
    };
    let base = match body.get(..2)? {
        "0x" | "0X" => 16,
        "0o" => 8,
        "0b" => 2,
        _ => return None,
    };
    let digits = &body[2..];
    if digits.starts_with(['+', '-']) {
        return None;
    }
    let number = u128::from_str_radix(digits, base).ok()?;
    Some(format!("{sign}{number}"))
}

const FEW: usize = 24;

#[derive(Default)]
pub struct Fields {
    names: HashSet<String>,
    pub list: Vec<(String, Value)>,
}

impl Fields {
    pub fn push(&mut self, key: String, value: Value) {
        if self.list.len() == FEW {
            self.names.extend(self.list.iter().map(|(key, _)| key.clone()));
        }
        if self.list.len() >= FEW {
            self.names.insert(key.clone());
        }
        self.list.push((key, value));
    }

    pub fn has(&self, key: &str) -> bool {
        if self.list.len() > FEW {
            return self.names.contains(key);
        }
        self.list.iter().any(|(known, _)| known == key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_numbers() {
        for (text, wanted) in [
            ("1", Some("1")),
            ("-1.50", Some("-1.50")),
            ("+3", Some("3")),
            (".5", Some("0.5")),
            ("5.", Some("5.0")),
            ("1E+5", Some("1e+5")),
            ("007", None),
            ("1.2.3", None),
            (".", None),
            ("", None),
            ("1e", None),
        ] {
            assert_eq!(decimal(text).as_deref(), wanted, "{text}");
        }
        assert_eq!(radix("0xFF").as_deref(), Some("255"));
        assert_eq!(radix("-0o17").as_deref(), Some("-15"));
        assert_eq!(radix("0x"), None);
        assert_eq!(radix("è"), None);
    }
}
