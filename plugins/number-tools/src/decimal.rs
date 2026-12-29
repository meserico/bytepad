use std::{borrow::Cow, ops::Range};

const MAX_DIGITS: usize = 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Decimal {
    pub value: i128,
    pub scale: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Style {
    pub decimal: char,
    pub group: Option<char>,
    pub width: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub range: Range<usize>,
    pub number: Decimal,
    pub style: Style,
    pub attached: bool,
    pub exponent: bool,
}

fn scale_up(value: i128, by: u32) -> Option<i128> {
    if by == 0 || value == 0 {
        return Some(value);
    }
    value.checked_mul(10i128.checked_pow(by)?)
}

impl Decimal {
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim().replace(',', ".").replace('−', "-");
        let digits = text.strip_prefix(['-', '+']).unwrap_or(&text);
        let (whole, part) = digits.split_once('.').unwrap_or((digits, ""));
        let number = Self::from_digits(whole, part)?;
        Some(if text.starts_with('-') { number.negate() } else { number })
    }

    fn from_digits(whole: &str, part: &str) -> Option<Self> {
        let count = whole.len() + part.len();
        if !(1..=MAX_DIGITS).contains(&count) || !whole.bytes().chain(part.bytes()).all(|b| b.is_ascii_digit()) {
            return None;
        }
        let digits = whole.bytes().chain(part.bytes()).map(|byte| byte - b'0');
        let value = if count < 19 {
            i128::from(digits.fold(0, |value, digit| value * 10 + u64::from(digit)))
        } else {
            digits.fold(0, |value, digit| value * 10 + i128::from(digit))
        };
        Some(Self {
            value,
            scale: part.len() as u32,
        })
    }

    fn negate(self) -> Self {
        Self {
            value: -self.value,
            ..self
        }
    }

    fn shift(self, exponent: i32) -> Option<Self> {
        let scale = i64::from(self.scale) - i64::from(exponent);
        if scale >= 0 {
            let scale = u32::try_from(scale).ok().filter(|scale| *scale <= 36)?;
            return Some(Self { scale, ..self });
        }
        Some(Self {
            value: scale_up(self.value, u32::try_from(-scale).ok()?)?,
            scale: 0,
        })
    }

    pub fn add(self, other: Self) -> Option<Self> {
        let scale = self.scale.max(other.scale);
        let a = scale_up(self.value, scale - self.scale)?;
        let b = scale_up(other.value, scale - other.scale)?;
        Some(Self {
            value: a.checked_add(b)?,
            scale,
        })
    }

    pub fn times(self, factor: i128) -> Option<Self> {
        Some(Self {
            value: self.value.checked_mul(factor)?,
            ..self
        })
    }

    pub fn less(self, other: Self) -> bool {
        if self.scale == other.scale {
            return self.value < other.value;
        }
        match self.add(other.negate()) {
            Some(difference) => difference.value < 0,
            None => self.approximate() < other.approximate(),
        }
    }

    fn approximate(self) -> f64 {
        self.value as f64 / 10f64.powi(self.scale as i32)
    }

    pub fn divide(self, by: i128) -> Option<Self> {
        let extra = 10u32.saturating_sub(self.scale);
        let value = scale_up(self.value, extra)?;
        Some(Self {
            value: divide_rounded(value, by),
            scale: self.scale + extra,
        })
    }

    pub fn round(self, places: u32) -> Self {
        if self.scale <= places {
            return self;
        }
        match 10i128.checked_pow(self.scale - places) {
            Some(unit) => Self {
                value: divide_rounded(self.value, unit),
                scale: places,
            },
            None => Self {
                value: 0,
                scale: places,
            },
        }
    }

    pub fn trim(mut self) -> Self {
        while self.scale > 0 && self.value % 10 == 0 {
            self.value /= 10;
            self.scale -= 1;
        }
        self
    }

    pub fn show(self, style: Style) -> String {
        let scale = self.scale as usize;
        if scale == 0
            && style.group.is_none()
            && style.width <= 1
            && let Ok(value) = i64::try_from(self.value)
        {
            return value.to_string();
        }
        let digits = format!("{:0width$}", self.value.unsigned_abs(), width = scale + 1);
        let (whole, part) = digits.split_at(digits.len() - scale);
        let mut text = String::from(if self.value < 0 { "-" } else { "" });
        let padded = format!("{whole:0>width$}", width = style.width);
        for (index, digit) in padded.chars().enumerate() {
            if let Some(group) = style.group
                && index > 0
                && (padded.len() - index).is_multiple_of(3)
            {
                text.push(group);
            }
            text.push(digit);
        }
        if scale > 0 {
            text.push(style.decimal);
            text.push_str(part);
        }
        text
    }
}

fn divide_rounded(value: i128, by: i128) -> i128 {
    let (whole, rest) = (value / by, value % by);
    let up = rest.unsigned_abs() >= by.unsigned_abs() - rest.unsigned_abs();
    whole
        + if up && rest != 0 {
            value.signum() * by.signum()
        } else {
            0
        }
}

fn count_digits(bytes: &[u8]) -> usize {
    bytes.iter().take_while(|byte| byte.is_ascii_digit()).count()
}

pub fn scan(text: &str, comma: bool) -> Vec<Found> {
    let bytes = text.as_bytes();
    let (decimal, group) = if comma { (b',', b'.') } else { (b'.', b',') };
    let digit_at = |at: usize| bytes.get(at).is_some_and(u8::is_ascii_digit);
    let mut found = Vec::new();
    let mut at = 0;
    let mut pieces_until = 0;
    while at < bytes.len() {
        let skipped = bytes[at..]
            .iter()
            .position(|byte| byte.is_ascii_digit() || *byte == decimal);
        let Some(skipped) = skipped else { break };
        at += skipped;
        let before = text[..at].chars().next_back();
        let attached = before.is_some_and(|c| c.is_alphabetic() || c == '_');
        let leading = bytes[at] == decimal
            && digit_at(at + 1)
            && at >= pieces_until
            && !before.is_some_and(|c| c.is_alphanumeric() || matches!(c, '_' | '.' | ',' | ')'));
        if !bytes[at].is_ascii_digit() && !leading {
            at += 1;
            continue;
        }
        if bytes[at] == b'0' && !attached && matches!(bytes.get(at + 1), Some(b'x' | b'X' | b'b' | b'B' | b'o' | b'O'))
        {
            let hex = bytes[at + 2..]
                .iter()
                .take_while(|byte| byte.is_ascii_alphanumeric())
                .count();
            if hex > 0 {
                at += 2 + hex;
                continue;
            }
        }
        let start = at;
        let first = count_digits(&bytes[at..]);
        let mut end = at + first;
        let mut grouped = false;
        if at >= pieces_until && (1..=3).contains(&first) && bytes[at] != b'0' {
            while bytes.get(end) == Some(&group) && count_digits(&bytes[end + 1..]) == 3 {
                end += 4;
                grouped = true;
            }
        }
        let whole = &text[start..end];
        let mut part = "";
        if at >= pieces_until && bytes.get(end) == Some(&decimal) && digit_at(end + 1) {
            let length = count_digits(&bytes[end + 1..]);
            let stop = end + 1 + length;
            if bytes.get(stop) == Some(&decimal) && digit_at(stop + 1) {
                let run = bytes[start..]
                    .iter()
                    .take_while(|byte| byte.is_ascii_digit() || **byte == decimal)
                    .count();
                pieces_until = start + run;
            } else {
                part = &text[end + 1..stop];
                end = stop;
            }
        }
        let mut exponent = 0;
        let mut has_exponent = false;
        if !attached && matches!(bytes.get(end), Some(b'e' | b'E')) {
            let sign = usize::from(matches!(bytes.get(end + 1), Some(b'+' | b'-')));
            let length = count_digits(bytes.get(end + 1 + sign..).unwrap_or_default());
            let stop = end + 1 + sign + length;
            if length > 0 && !bytes.get(stop).is_some_and(u8::is_ascii_alphabetic) {
                exponent = text[end + 1..stop].parse().unwrap_or(i32::MAX);
                has_exponent = true;
                end = stop;
            }
        }
        at = end;
        let sign = ['-', '−']
            .into_iter()
            .find(|sign| before == Some(*sign))
            .filter(|sign| {
                let left = text[..start - sign.len_utf8()].chars().next_back();
                left.is_none_or(|c| c.is_whitespace() || "([{=:;,|\"'<>*/+".contains(c))
            });
        let digits = if grouped {
            Cow::Owned(whole.replace(char::from(group), ""))
        } else {
            Cow::Borrowed(whole)
        };
        let Some(number) = Decimal::from_digits(&digits, part).and_then(|number| number.shift(exponent)) else {
            continue;
        };
        found.push(Found {
            range: start - sign.map_or(0, char::len_utf8)..end,
            number: if sign.is_some() { number.negate() } else { number },
            style: Style {
                decimal: char::from(decimal),
                group: grouped.then_some(char::from(group)),
                width: if digits.starts_with('0') {
                    digits.len()
                } else {
                    usize::from(!digits.is_empty())
                },
            },
            attached,
            exponent: has_exponent,
        });
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn numbers(text: &str, comma: bool) -> Vec<String> {
        let style = Style {
            decimal: '.',
            group: None,
            width: 1,
        };
        scan(text, comma)
            .into_iter()
            .map(|found| found.number.show(style))
            .collect()
    }

    #[test]
    fn finds_numbers() {
        assert_eq!(
            numbers("a -5 3-4 1,234.50 (−2)", false),
            ["-5", "3", "4", "1234.50", "-2"]
        );
        assert_eq!(numbers("1,2,3 1,234,567 .5", false), ["1", "2", "3", "1234567", "0.5"]);
        assert_eq!(numbers("1.234,5 € 2,5", true), ["1234.5", "2.5"]);
        assert_eq!(
            numbers("1.2.3 2026-12-29 0xFF 1.5e3 2e-2", false),
            ["1", "2", "3", "2026", "12", "29", "1500", "0.02"]
        );
        assert_eq!(numbers("item07 è9", false), ["7", "9"]);
        assert_eq!(numbers(&"9".repeat(99), false), [""; 0]);
        assert_eq!(numbers("1e999999999999 0x 5.", false), ["0", "5"]);
    }

    #[test]
    fn arithmetic() {
        let number = |text| Decimal::parse(text).unwrap();
        let show = |number: Decimal| {
            number.show(Style {
                decimal: ',',
                group: Some('.'),
                width: 1,
            })
        };
        assert_eq!(show(number("1234567.5").add(number("0.25")).unwrap()), "1.234.567,75");
        assert_eq!(show(number("-2.5").round(0)), "-3");
        assert_eq!(show(number("2.449").round(1)), "2,4");
        assert_eq!(show(number("10").divide(3).unwrap()), "3,3333333333");
        assert_eq!(show(number("10").divide(4).unwrap().trim()), "2,5");
        assert!(number("-1").less(number("0.5")));
        assert_eq!(Decimal::parse("x"), None);
        assert_eq!(Decimal::parse(""), None);
    }
}
