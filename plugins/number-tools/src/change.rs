use crate::decimal::{Decimal, Found, Style, scan};

fn rewrite(text: &str, comma: bool, change: impl Fn(&Found) -> Option<String>) -> String {
    let mut result = String::with_capacity(text.len());
    let mut from = 0;
    for found in scan(text, comma) {
        if let Some(new) = change(&found) {
            result.push_str(&text[from..found.range.start]);
            result.push_str(&new);
            from = found.range.end;
        }
    }
    result.push_str(&text[from..]);
    result
}

pub fn step(text: &str, comma: bool, step: Decimal) -> String {
    rewrite(text, comma, |found| {
        let sum = found.number.add(step).filter(|_| !found.exponent)?;
        Some(sum.show(found.style))
    })
}

pub fn round(text: &str, comma: bool, places: u32) -> String {
    rewrite(text, comma, |found| {
        let fits = found.exponent || found.attached || found.number.scale <= places;
        (!fits).then(|| found.number.round(places).show(found.style))
    })
}

pub fn separate(text: &str, comma: bool, decimal: char, group: Option<char>) -> String {
    rewrite(text, comma, |found| {
        let style = Style {
            decimal,
            group: group.filter(|_| found.style.width <= 1),
            width: found.style.width,
        };
        (!found.exponent && !found.attached).then(|| found.number.show(style))
    })
}

#[derive(Default, Debug, PartialEq)]
pub struct Statistics {
    pub count: usize,
    pub sum: Option<Decimal>,
    pub average: Option<Decimal>,
    pub smallest: Decimal,
    pub largest: Decimal,
}

pub fn statistics<'a>(texts: impl Iterator<Item = &'a str>, comma: bool) -> Option<Statistics> {
    let mut numbers = Vec::new();
    for text in texts {
        numbers.extend(
            scan(text, comma)
                .into_iter()
                .filter(|found| !found.attached)
                .map(|found| found.number),
        );
    }
    let first = *numbers.first()?;
    let sum = numbers
        .iter()
        .try_fold(Decimal::default(), |sum, number| sum.add(*number));
    let pick = |a: Decimal, b: &Decimal, smaller: bool| if b.less(a) == smaller && *b != a { *b } else { a };
    Some(Statistics {
        count: numbers.len(),
        sum,
        average: sum.and_then(|sum| sum.divide(numbers.len() as i128)).map(Decimal::trim),
        smallest: numbers.iter().fold(first, |a, b| pick(a, b, true)),
        largest: numbers.iter().fold(first, |a, b| if a.less(*b) { *b } else { a }),
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Decimal,
    Hexadecimal,
    Octal,
    Binary,
    Letters,
    Capitals,
}

#[derive(Clone, Copy, Debug)]
pub struct Sequence {
    start: Decimal,
    step: Decimal,
    width: usize,
    kind: Kind,
}

fn letters_value(text: &str) -> Option<i128> {
    let letters = (1..=8).contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_lowercase());
    letters.then(|| {
        text.bytes()
            .fold(0, |value, byte| value * 26 + i128::from(byte - b'a') + 1)
    })
}

fn letters(mut value: i128) -> String {
    let mut text = Vec::new();
    while value > 0 {
        value -= 1;
        text.push(b'a' + (value % 26) as u8);
        value /= 26;
    }
    text.iter().rev().map(|byte| char::from(*byte)).collect()
}

impl Sequence {
    pub fn new(start: &str, step: &str, width: usize, kind: Kind) -> Option<Self> {
        let lower = start.trim().to_lowercase();
        let based = |radix, prefix: &str| {
            let (digits, sign) = lower
                .strip_prefix('-')
                .map_or((lower.as_str(), 1), |digits| (digits, -1));
            let value = i128::from_str_radix(digits.strip_prefix(prefix).unwrap_or(digits), radix).ok()?;
            Some(Decimal {
                value: value.checked_mul(sign)?,
                scale: 0,
            })
        };
        let start = match kind {
            Kind::Decimal => Decimal::parse(&lower)?,
            Kind::Hexadecimal => based(16, "0x")?,
            Kind::Octal => based(8, "0o")?,
            Kind::Binary => based(2, "0b")?,
            Kind::Letters | Kind::Capitals => match letters_value(&lower) {
                Some(value) => Decimal { value, scale: 0 },
                None => Decimal::parse(&lower)?,
            },
        };
        let step = Decimal::parse(step)?;
        let whole = kind == Kind::Decimal || (start.scale == 0 && step.scale == 0);
        whole.then_some(Self {
            start,
            step,
            width,
            kind,
        })
    }

    pub fn at(&self, index: usize, comma: bool) -> String {
        let Some(number) = self.step.times(index as i128).and_then(|offset| self.start.add(offset)) else {
            return String::new();
        };
        let (sign, value) = (if number.value < 0 { "-" } else { "" }, number.value.unsigned_abs());
        let width = self.width;
        match self.kind {
            Kind::Decimal => number.show(Style {
                decimal: if comma { ',' } else { '.' },
                group: None,
                width: width.max(1),
            }),
            Kind::Hexadecimal => format!("{sign}{value:0width$X}"),
            Kind::Octal => format!("{sign}{value:0width$o}"),
            Kind::Binary => format!("{sign}{value:0width$b}"),
            Kind::Letters => letters(number.value),
            Kind::Capitals => letters(number.value).to_uppercase(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rewrites_numbers_only() {
        let one = Decimal::parse("1").unwrap();
        let minus = Decimal::parse("-0.5").unwrap();
        assert_eq!(step("a07 è 9 -1 1,999 0xF 1e3", false, one), "a08 è 10 0 2,000 0xF 1e3");
        assert_eq!(step("1 v1.2.3", false, minus), "0.5 v0.5.1.5.2.5");
        assert_eq!(round("1.005 2.5 3 v1.55", false, 2), "1.01 2.5 3 v1.55");
        assert_eq!(
            separate("1234567.5 007 12", false, ',', Some('.')),
            "1.234.567,5 007 12"
        );
        assert_eq!(separate("1.234,50", true, '.', None), "1234.50");
    }

    #[test]
    fn statistics_of_numbers() {
        let made = statistics(["3 1.5", "x9 -2"].into_iter(), false).unwrap();
        let number = |text| Decimal::parse(text).unwrap();
        assert_eq!((made.count, made.sum), (3, Some(number("2.5"))));
        assert_eq!((made.smallest, made.largest), (number("-2"), number("3")));
        assert_eq!(made.average, Some(number("0.8333333333")));
        assert_eq!(statistics(["x"].into_iter(), false), None);
        assert_eq!(statistics(["2 1 2"].into_iter(), false).unwrap().smallest, number("1"));
    }

    #[test]
    fn sequences() {
        let list = |start: &str, step: &str, width, kind| -> Vec<String> {
            let sequence = Sequence::new(start, step, width, kind).unwrap();
            (0..3).map(|index| sequence.at(index, false)).collect()
        };
        assert_eq!(list("8", "1", 2, Kind::Decimal), ["08", "09", "10"]);
        assert_eq!(list("1", "-0.5", 0, Kind::Decimal), ["1.0", "0.5", "0.0"]);
        assert_eq!(list("fe", "1", 0, Kind::Hexadecimal), ["FE", "FF", "100"]);
        assert_eq!(list("0b1", "1", 3, Kind::Binary), ["001", "010", "011"]);
        assert_eq!(list("Y", "1", 0, Kind::Capitals), ["Y", "Z", "AA"]);
        assert_eq!(list("1", "1", 0, Kind::Letters), ["a", "b", "c"]);
        assert_eq!(list("b", "-1", 0, Kind::Letters), ["b", "a", ""]);
        for (start, step) in [("", "1"), ("é", "1"), ("1", ""), ("1.5", "1")] {
            assert!(Sequence::new(start, step, 0, Kind::Hexadecimal).is_none());
        }
    }
}
